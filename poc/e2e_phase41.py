#!/usr/bin/env python3
"""Day 64 / Batch WM-OPS：仓储作业目录 + 38 个真实表页面端到端。"""
import os
import pathlib
import sys

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
SHOTS = HERE / "intl-shots"
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
PASSED = 0
FAILED = 0
ERRORS = []

PAGES = [
    ("/warehouse-ops/arrival-notice", "仓储到货通知", "wm_arrival_notice", "Arrival Notices"),
    ("/warehouse-ops/arrival-notice-line", "仓储到货通知明细", "wm_arrival_notice_line", "WM Arrival Notice Line"),
    ("/warehouse-ops/barcode", "仓储条码", "wm_barcode", "WM Barcode"),
    ("/warehouse-ops/barcode-config", "仓储条码配置", "wm_barcode_config", "WM Barcode Config"),
    ("/warehouse-ops/batch", "批次", "wm_batch", "Batches"),
    ("/warehouse-ops/batch-number-receipt", "仓储批次号收货", "wm_batch_number_receipt", "WM Batch Number Receipt"),
    ("/warehouse-ops/certified-arrival-command", "仓储认证到货指令", "wm_certified_arrival_command", "WM Certified Arrival Command"),
    ("/warehouse-ops/certified-iqc-evidence", "仓储认证IQC凭证", "wm_certified_iqc_evidence", "WM Certified IQC Evidence"),
    ("/warehouse-ops/certified-receipt-posting", "仓储认证收货过账", "wm_certified_receipt_posting", "WM Certified Receipt Posting"),
    ("/warehouse-ops/certified-receive-command", "仓储认证收货指令", "wm_certified_receive_command", "WM Certified Receive Command"),
    ("/warehouse-ops/document-sn", "仓储文档序列号", "wm_document_sn", "WM Document SN"),
    ("/warehouse-ops/historical-inbound-amount", "仓储历史入库金额", "wm_historical_inbound_amount", "WM Historical Inbound Amount"),
    ("/warehouse-ops/material-handover", "仓储物料交接", "wm_material_handover", "WM Material Handover"),
    ("/warehouse-ops/material-handover-line", "仓储物料交接明细", "wm_material_handover_line", "WM Material Handover Line"),
    ("/warehouse-ops/material-receive", "仓储物料收货", "wm_material_receive", "WM Material Receive"),
    ("/warehouse-ops/material-receive-detail", "仓储物料收货明细", "wm_material_receive_detail", "WM Material Receive Detail"),
    ("/warehouse-ops/material-receive-line", "仓储物料收货明细", "wm_material_receive_line", "WM Material Receive Line"),
    ("/warehouse-ops/material-return", "生产退料单", "wm_material_return", "Material Return Orders"),
    ("/warehouse-ops/material-return-line", "生产退料明细", "wm_material_return_line", "Material Return Lines"),
    ("/warehouse-ops/material-stock", "库存台账", "wm_material_stock", "Inventory Ledger"),
    ("/warehouse-ops/material-stock-tx", "库存流水", "wm_material_stock_tx", "Stock Transactions"),
    ("/warehouse-ops/misc-issue", "其他出库单", "wm_misc_issue", "Other Outbound Orders"),
    ("/warehouse-ops/misc-issue-line", "其他出库明细", "wm_misc_issue_line", "Other Outbound Lines"),
    ("/warehouse-ops/misc-recpt", "其他入库单", "wm_misc_recpt", "Other Inbound Orders"),
    ("/warehouse-ops/misc-recpt-line", "其他入库明细", "wm_misc_recpt_line", "Other Inbound Lines"),
    ("/warehouse-ops/ordinary-purchase-uom-snapshot", "仓储普通采购单位快照", "wm_ordinary_purchase_uom_snapshot", "WM Ordinary Purchase UOM Snapshot"),
    ("/warehouse-ops/pda-command-receipt", "仓储PDA指令收货", "wm_pda_command_receipt", "WM PDA Command Receipt"),
    ("/warehouse-ops/pda-sales-issue-command", "仓储PDA销售出库指令", "wm_pda_sales_issue_command", "WM PDA Sales Issue Command"),
    ("/warehouse-ops/picking-rule", "仓储拣货规则", "wm_picking_rule", "WM Picking Rule"),
    ("/warehouse-ops/production-issue", "生产领料单", "wm_production_issue", "Production Issue Orders"),
    ("/warehouse-ops/production-issue-line", "生产领料明细", "wm_production_issue_line", "Production Issue Lines"),
    ("/warehouse-ops/production-recpt", "仓储生产入库", "wm_production_recpt", "WM Production Recpt"),
    ("/warehouse-ops/production-stage-final", "仓储生产工序最终", "wm_production_stage_final", "WM Production Stage Final"),
    ("/warehouse-ops/purchase-receive-writeback", "仓储采购收货回写", "wm_purchase_receive_writeback", "WM Purchase Receive Writeback"),
    ("/warehouse-ops/putaway-rule", "仓储上架规则", "wm_putaway_rule", "WM Putaway Rule"),
    ("/warehouse-ops/receipt-amount-correction", "仓储收货金额更正", "wm_receipt_amount_correction", "WM Receipt Amount Correction"),
    ("/warehouse-ops/receipt-iqc-birth", "仓储收货IQC出生", "wm_receipt_iqc_birth", "WM Receipt IQC Birth"),
    ("/warehouse-ops/sales-issue", "销售出库单", "wm_sales_issue", "Sales Issues"),
]


def check(name, cond, detail=""):
    global PASSED, FAILED
    if cond:
        PASSED += 1
        print("  PASS ", name)
    else:
        FAILED += 1
        print("  FAIL ", name, str(detail)[:300])


def main():
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True)
        context = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = context.new_page()
        page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

        def on_console(m):
            if m.type == "error" and not any(x in m.text for x in ["status of 400", "status of 403", "status of 401", "status of 404"]):
                ERRORS.append(f"console {m.text}")

        page.on("console", on_console)
        page.goto(BASE + "/index.html", wait_until="networkidle")
        page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
        page.fill("#username", "admin")
        page.fill("#password", "admin123")
        page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
        page.click(".login-btn")
        page.wait_for_url("**/workspace.html", timeout=10000)
        page.wait_for_selector(".nav-item", timeout=10000)
        page.wait_for_timeout(1000)
        sidebar = page.locator(".sidebar")
        check("左侧菜单出现 仓储作业", "仓储作业" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="仓储作业").first
            item.click()
            page.wait_for_timeout(400)
        except Exception:
            pass
        nav = sidebar.inner_text()
        for route, title, table, en in PAGES:
            check("子菜单 " + title, title in nav)

        for route, label, table, en in PAGES:
            page.evaluate("(h) => { location.hash = h; }", "#" + route)
            try:
                page.wait_for_function("(t) => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf(t) >= 0; }", arg=label, timeout=8000)
            except Exception:
                pass
            page.wait_for_timeout(100)
            h1 = page.locator(".page-head h1").inner_text() if page.locator(".page-head h1").count() else ""
            ok = (label in h1 and table in h1 and page.locator(".placeholder").count() == 0
                  and page.locator("#table-search").count() > 0 and page.locator("#btn-add-record").count() > 0)
            check(f"{route} 渲染 {label}", ok, h1)

        page.select_option("#lang-select", "en")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/warehouse-ops/arrival-notice'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Arrival Notices') >= 0; }", timeout=8000)
        check("English 标题 Arrival Notices", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/warehouse-ops/arrival-notice'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('آمدگی اطلاعنامے') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase41-wmops.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 64 phase41 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
