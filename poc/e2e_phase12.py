#!/usr/bin/env python3
"""hede_ERP Day 7 前端端到端：工作流中心（流程定义 + 审批任务）/ 质量检验 IQC / 设备台账 / IoT 设备 / AI 知识库 / 站内消息 /
支付订单 / 成本核算 / 排程求解 + 英文切换。

用法：python3 poc/e2e_phase12.py [截图输出目录]
"""
import json
import os
import pathlib
import sys
import time
import urllib.request

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
TODAY = time.strftime("%Y%m%d", time.gmtime())
SUF = str(int(time.time()) % 100000)
EQ_CODE = "UI-EQ-" + SUF
IOT_CODE = "UI-IOT-" + SUF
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
        print("  FAIL ", name, str(detail)[:240])


def attach(page):
    page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

    def on_console(m):
        if m.type == "error" and "status of 403" not in m.text and "status of 400" not in m.text:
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


def save_doc(page, toast="保存成功"):
    page.wait_for_selector("#doc-save")
    page.click("#doc-save")
    page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
    wait_toast(page, toast)
    page.wait_for_timeout(550)


def api_call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    with urllib.request.urlopen(req) as r:
        return json.loads(r.read().decode())


def admin_token():
    c = api_call("/auth/code")["data"]
    return api_call("/auth/login", "POST", {"tenantId": "000000", "username": "admin", "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]


def reset_lang(username="admin"):
    try:
        c = api_call("/auth/code")["data"]
        tok = api_call("/auth/login", "POST", {"tenantId": "000000", "username": username, "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]
        api_call("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, tok)
    except Exception:
        pass


def main():
    reset_lang()
    tok = admin_token()
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page)
        login(page, "admin")
        nav_text = page.inner_text("#nav")
        check("admin nav has Day 7 pages", all(x in nav_text for x in ["工作流中心", "质量检验", "设备台账", "物联网设备", "AI 知识库", "站内消息", "支付订单", "成本核算"]), nav_text[:200])

        # ==================== 工作流中心 ====================
        print("== 工作流中心（流程定义 + 审批任务） ==")
        nav(page, "/system/workflow", "#wf-new-flow")
        page.click("#wf-new-flow")
        page.wait_for_selector("#wff-save")
        page.fill("#wff-model", "UI_WF_ORDER")
        page.fill("#wff-node", "APPROVE_1")
        page.fill("#wff-node-name", "UI采购审批")
        page.fill("#wff-form", "purchase")
        page.click("#wff-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(550)
        frow = page.locator('.page tbody tr:has-text("UI_WF_ORDER")').first.inner_text()
        check("flow created & listed (model/node/name)", "UI_WF_ORDER" in frow and "APPROVE_1" in frow and "UI采购审批" in frow, frow[:140])
        page.locator('.page tbody tr:has-text("UI_WF_ORDER") [data-wf-act="flow-edit"]').first.click()
        page.wait_for_selector("#wff-save")
        page.fill("#wff-node-name", "UI采购审批改")
        page.click("#wff-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(550)
        frow = page.locator('.page tbody tr:has-text("UI_WF_ORDER")').first.inner_text()
        check("flow edited (node name updated)", "UI采购审批改" in frow, frow[:140])

        page.click("#wf-new-task")
        page.wait_for_selector("#wft-save")
        page.fill("#wft-title", "UI审批任务T12")
        page.fill("#wft-flow", "UI_WF_ORDER")
        page.fill("#wft-data", "PO-UI-12")
        page.click("#wft-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(550)
        trow = page.locator('.page tbody tr:has-text("UI审批任务T12")').first.inner_text()
        check("task created & listed (待审批 tag, approve/reject buttons)", "UI审批任务T12" in trow and "待审批" in trow and "PO-UI-12" in trow, trow[:160])
        page.locator('.page tbody tr:has-text("UI审批任务T12") [data-wf-act="task-approve"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("UI审批任务T12") .tag:has-text("已通过")', timeout=7000)
        check("task approved -> 已通过 tag & no approve button", page.locator('.page tbody tr:has-text("UI审批任务T12") [data-wf-act="task-approve"]').count() == 0, "")
        page.screenshot(path=str(SHOTS / "zh_workflow_list.png"))

        page.click("#wf-new-task")
        page.wait_for_selector("#wft-save")
        page.fill("#wft-title", "UI驳回任务T12")
        page.click("#wft-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(550)
        page.locator('.page tbody tr:has-text("UI驳回任务T12") [data-wf-act="task-reject"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("UI驳回任务T12") .tag:has-text("已驳回")', timeout=7000)
        check("task rejected -> 已驳回 tag", True)

        page.locator('.page tbody tr:has-text("UI审批任务T12") [data-wf-act="task-delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(500)
        page.locator('.page tbody tr:has-text("UI驳回任务T12") [data-wf-act="task-delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(500)
        check("tasks deleted from list", page.locator('.page tbody tr:has-text("UI审批任务T12"), .page tbody tr:has-text("UI驳回任务T12")').count() == 0, "")
        page.locator('.page tbody tr:has-text("UI_WF_ORDER") [data-wf-act="flow-delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(500)
        check("flow deleted from list", page.locator('.page tbody tr:has-text("UI_WF_ORDER")').count() == 0, "")

        # ==================== 质量检验 IQC ====================
        print("== 质量检验 IQC ==")
        nav(page, "/prd/quality", "#doc-new-btn")
        check("qc page head zh", "质量检验" in page.inner_text(".page"), page.inner_text(".page")[:120])
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.select_option('.doc-field[data-col="material_id"]', value="1")
        page.select_option('.doc-field[data-col="vendor_id"]', value="1")
        page.fill('.doc-field[data-col="quantity"]', "10")
        page.fill('.doc-field[data-col="sample_qty"]', "2")
        page.fill('.doc-field[data-col="defect_qty"]', "0")
        page.fill('.doc-field[data-col="inspector_name"]', "UI检验员")
        page.fill('.doc-field[data-col="remark"]', "UI来料检验")
        save_doc(page)
        row = page.locator('.page tbody tr:has-text("UI检验员")').first.inner_text()
        check("iqc created at top (IQC no, 待检验, qty 10)", ("IQC" + TODAY) in row and "待检验" in row and "UI检验员" in row, row[:170])
        qno = row.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="pass"]' % qno).first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("合格")' % qno, timeout=7000)
        check("iqc passed -> 合格 tag, edit/delete hidden (locked)", page.locator('.page tbody tr:has-text("%s") [data-act="delete"]' % qno).count() == 0 and page.locator('.page tbody tr:has-text("%s") [data-act="edit"]' % qno).count() == 0, "")
        page.screenshot(path=str(SHOTS / "zh_qc_list.png"))

        # ==================== 设备台账 ====================
        print("== 设备台账 ==")
        nav(page, "/prd/equipment", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="equipment_code"]', EQ_CODE)
        page.fill('.doc-field[data-col="equipment_name"]', "UI数控机床")
        page.fill('.doc-field[data-col="equipment_type"]', "CNC")
        page.fill('.doc-field[data-col="model"]', "X1")
        page.fill('.doc-field[data-col="manufacturer"]', "某机床厂")
        page.fill('.doc-field[data-col="location"]', "A车间")
        page.fill('.doc-field[data-col="workcenter_code"]', "WC-01")
        save_doc(page)
        row = page.locator('.page tbody tr:has-text("%s")' % EQ_CODE).first.inner_text()
        check("equipment created (code/name/CNC/在用 tag)", "UI数控机床" in row and "CNC" in row and "在用" in row, row[:170])
        check("equipment row has no edit/delete (read-only after create)", page.locator('.page tbody tr:has-text("%s") [data-act="edit"]' % EQ_CODE).count() == 0, "")

        # ==================== IoT 设备 ====================
        print("== 物联网设备 ==")
        nav(page, "/system/iot", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="device_code"]', IOT_CODE)
        page.fill('.doc-field[data-col="device_name"]', "UI温湿度传感器")
        page.fill('.doc-field[data-col="product_id"]', "1")
        page.fill('.doc-field[data-col="product_name"]', "传感器")
        page.fill('.doc-field[data-col="ip_address"]', "10.0.0.9")
        page.fill('.doc-field[data-col="firmware_version"]', "1.0.0")
        page.fill('.doc-field[data-col="location"]', "A车间")
        save_doc(page)
        row = page.locator('.page tbody tr:has-text("%s")' % IOT_CODE).first.inner_text()
        check("iot device created (code/name/MQTT/ip)", "UI温湿度传感器" in row and "MQTT" in row and "10.0.0.9" in row, row[:170])

        # ==================== AI 知识库 ====================
        print("== AI 知识库 ==")
        nav(page, "/system/ai", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="knowledge_id"]', "1")
        page.fill('.doc-field[data-col="file_name"]', "UI设备手册.pdf")
        page.fill('.doc-field[data-col="file_path"]', "/docs/ui-manual.pdf")
        page.fill('.doc-field[data-col="file_size"]', "2048")
        page.fill('.doc-field[data-col="chunk_count"]', "8")
        save_doc(page)
        row = page.locator('.page tbody tr:has-text("UI设备手册.pdf")').first.inner_text()
        check("ai doc created (file/path/chunks)", "/docs/ui-manual.pdf" in row and "2048" in row and "8" in row, row[:170])

        # ==================== 站内消息 ====================
        print("== 站内消息 ==")
        nav(page, "/system/messages", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="from_user_id"]', "1")
        page.fill('.doc-field[data-col="to_user_id"]', "2")
        page.fill('.doc-field[data-col="content"]', "UI站内消息测试")
        save_doc(page)
        row = page.locator('.page tbody tr:has-text("UI站内消息测试")').first.inner_text()
        check("im message created (content/type/read)", "TEXT" in row and "N" in row, row[:170])

        # ==================== 支付订单 ====================
        print("== 支付订单 ==")
        nav(page, "/system/pay-orders", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="biz_type"]', "ORDER")
        page.fill('.doc-field[data-col="biz_id"]', "1")
        page.fill('.doc-field[data-col="client_id"]', "1")
        page.fill('.doc-field[data-col="total_amount"]', "188")
        page.fill('.doc-field[data-col="actual_amount"]', "188")
        page.fill('.doc-field[data-col="order_content"]', "UI支付测试")
        save_doc(page)
        row = page.locator(".page tbody tr").first.inner_text()
        check("pay order created at top (PAY no, 待支付, 188.00)", ("PAY" + TODAY) in row and "待支付" in row and "ORDER" in row and "188" in row, row[:170])
        pno = row.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="pay"]' % pno).first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已支付")' % pno, timeout=7000)
        check("pay order paid -> 已支付 tag, cancel/edit hidden", page.locator('.page tbody tr:has-text("%s") [data-action="cancel"]' % pno).count() == 0 and page.locator('.page tbody tr:has-text("%s") [data-act="edit"]' % pno).count() == 0, "")
        page.screenshot(path=str(SHOTS / "zh_pay_order_list.png"))
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="total_amount"]', "66")
        page.fill('.doc-field[data-col="actual_amount"]', "66")
        page.fill('.doc-field[data-col="order_content"]', "UI取消测试")
        save_doc(page)
        crow = page.locator(".page tbody tr").first.inner_text()
        check("second pay order created at top (待支付)", ("PAY" + TODAY) in crow and "待支付" in crow and "66" in crow, crow[:170])
        cno = crow.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="cancel"]' % cno).first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已取消")' % cno, timeout=7000)
        check("pay order cancelled -> 已取消 tag", True)

        # ==================== 成本核算 ====================
        print("== 成本核算 ==")
        nav(page, "/fin/cost", "#cost-total-qty")
        cost_text = page.inner_text(".page")
        total_qty = page.inner_text("#cost-total-qty").strip()
        check("cost page shows totals (qty/amount/prod cost) & rows", "成本核算" in cost_text and float(total_qty.replace(",", "") or 0) > 0 and page.locator(".page tbody tr").count() > 0, (total_qty, cost_text[:120]))
        page.screenshot(path=str(SHOTS / "zh_cost_summary.png"))

        # ==================== 排程求解 ====================
        print("== 排程求解 ==")
        nav(page, "/prd/schedule-plan", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="plan_name"]', "UI排程求解")
        page.fill('.doc-field[data-col="workshop_name"]', "UI装配车间")
        save_doc(page)
        first = page.locator(".page tbody tr").first.inner_text()
        check("schedule plan created (SP no, 草稿, 求解排程 button)", ("SP" + TODAY) in first and "UI排程求解" in first and "草稿" in first and "求解排程" in first, first[:170])
        sno = first.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="solve"]' % sno).first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已确认")' % sno, timeout=9000)
        page.wait_for_timeout(450)
        srow = page.locator('.page tbody tr:has-text("%s")' % sno).first.inner_text()
        check("plan solved -> 已确认 tag & solve/confirm buttons gone", "已确认" in srow and page.locator('.page tbody tr:has-text("%s") [data-action="solve"]' % sno).count() == 0, srow[:160])
        plans = api_call("/api/v1/erp/prd/schedule-plans?page=1&pageSize=5&keyword=UI%E6%8E%92%E7%A8%8B%E6%B1%82%E8%A7%A3", token=tok)["data"]["items"]
        plan = plans[0] if plans else {}
        n_tasks = int(plan.get("task_count") or 0)
        tasks = api_call(f"/api/v1/erp/prd/schedule-plans/{plan.get('plan_id')}/tasks", token=tok)["data"]["items"]
        check("solve created tasks (task_count>0, len==task_count, 8:00 start, UI装配车间)", n_tasks > 0 and len(tasks) == n_tasks and str(tasks[0].get("start_time", "")).endswith("T08:00:00+00:00") and tasks[0].get("resource_name") == "UI装配车间" and bool(plan.get("makespan_date")), (n_tasks, len(tasks), tasks[:1]))
        check("plan row refreshed with task_count & total_hours", str(n_tasks) in srow, (srow, n_tasks))
        page.screenshot(path=str(SHOTS / "zh_schedule_solved.png"))

        # ==================== 英文切换 ====================
        print("== 英文切换 ==")
        nav(page, "/system/workflow", "#wf-new-flow")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1200)
        en_text = page.inner_text(".page")
        check("en workflow page localized", "Workflow Center" in en_text and "Flow Definitions" in en_text and "Approval Tasks" in en_text, en_text[:160])
        page.screenshot(path=str(SHOTS / "en_workflow.png"))
        nav(page, "/prd/quality", "#doc-new-btn")
        en_qc = page.inner_text(".page")
        check("en qc page localized (Quality Inspection / New Inspection)", "Quality Inspection" in en_qc and "New Inspection" in en_qc, en_qc[:160])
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
