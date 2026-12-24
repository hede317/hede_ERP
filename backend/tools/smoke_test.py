#!/usr/bin/env python3
"""hede_ERP 国际版接口冒烟测试。

前置：后端已启动（默认 http://127.0.0.1:8082，HEDE_ERP_CAPTCHA_DEBUG=true 便于自动登录）。
用法：python3 tools/smoke_test.py [base_url]
"""
import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8082"
LANGS = ["zh", "en", "pt", "fr", "ur", "bn"]
PASSED = 0
FAILED = 0
ADMIN_TOKEN = None


def call(path, method="GET", body=None, headers=None):
    h = {"Content-Type": "application/json"}
    if ADMIN_TOKEN and not (headers or {}).get("Authorization"):
        h["Authorization"] = "Bearer " + ADMIN_TOKEN
    if headers:
        h.update(headers)
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(BASE + path, data=data, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as resp:
            return resp.status, json.loads(resp.read().decode())
    except urllib.error.HTTPError as exc:
        raw = exc.read().decode()
        try:
            return exc.code, json.loads(raw)
        except Exception:  # noqa: BLE001
            return exc.code, {"raw": raw}


def check(name, condition, detail=""):
    global PASSED, FAILED
    if condition:
        PASSED += 1
        print(f"  PASS  {name}")
    else:
        FAILED += 1
        print(f"  FAIL  {name}  {detail}")


def login(lang):
    _, code_body = call(f"/auth/code?lang={lang}")
    data = code_body["data"]
    _, resp = call(
        f"/auth/login?lang={lang}",
        "POST",
        {
            "tenantId": "000000",
            "username": "admin",
            "password": "admin123",
            "code": data["debugCode"],
            "uuid": data["uuid"],
            "clientId": "smoke-test",
        },
    )
    return resp


def main():
    global ADMIN_TOKEN
    print("== health / locales ==")
    status, health = call("/health")
    check("health 200", status == 200 and health.get("status") == "ok", str(health))
    check("6 locales", health.get("locales") == ["zh-CN", "en-US", "pt-BR", "fr-FR", "ur-PK", "bn-BD"], str(health))
    _, locales = call("/api/v1/i18n/locales")
    items = locales["data"]["locales"]
    check("locales metadata", len(items) == 6 and [x["rtl"] for x in items] == [False, False, False, False, True, False], str(items))

    print("== auth / menus in 6 languages ==")
    for lang in LANGS:
        resp = login(lang)
        token = (resp.get("data") or {}).get("access_token") if resp.get("code") == 200 else None
        check(f"[{lang}] login", bool(token), str(resp)[:120])
        if not token:
            continue
        if ADMIN_TOKEN is None:
            ADMIN_TOKEN = token
        _, routers = call(f"/getRouters?lang={lang}", headers={"Authorization": "Bearer " + token})
        data = routers.get("data") or []
        leaf = sum(len(x.get("children", [])) if x.get("children") else 1 for x in data)
        check(f"[{lang}] menus from sys_menu (45 groups / 741 pages)", len(data) == 45 and leaf == 741 and all(x["meta"]["title"] for x in data), str(routers)[:160])
        _, info = call("/system/user/getInfo", headers={"Authorization": "Bearer " + token, "X-Locale": lang})
        check(f"[{lang}] getInfo", info.get("code") == 200 and info["data"]["user"]["userName"] == "admin", str(info)[:120])

    print("== finance: accounts & reports ==")
    names = {}
    for lang in LANGS:
        _, accounts = call(f"/api/v1/erp/fin/accounts?lang={lang}")
        rows = accounts["data"]
        names[lang] = rows[1]["account_name"]
        check(f"[{lang}] accounts localized ({len(rows)})", len(rows) >= 30 and bool(names[lang]), str(accounts)[:120])
    check("account names differ per language", len(set(names.values())) == 6, str(names))

    _, tb = call("/api/v1/erp/fin/trial-balance?lang=en&fiscalYear=2026&periodNo=11")
    tb_data = tb["data"]
    check("trial balance balanced (2026-11)", tb_data["balanced"] and len(tb_data["rows"]) > 0, str(tb_data["totals"]))
    _, bs = call("/api/v1/erp/fin/balance-sheet?lang=en&fiscalYear=2026&periodNo=11")
    bs_data = bs["data"]
    check("balance sheet balanced (2026-11)", bs_data["balanced"] and bs_data["assets"]["total"] != "0.00", str(bs_data["difference"]))
    _, inc = call("/api/v1/erp/fin/income-statement?lang=en&fiscalYear=2026&periodNo=11")
    inc_data = inc["data"]
    check("income statement (2026-11)", inc_data["revenue"]["total"] == "892.50" and inc_data["netProfit"] == "892.50", str(inc_data))

    print("== finance: voucher lifecycle ==")
    _, bad = call(
        "/api/v1/erp/fin/vouchers",
        "POST",
        {"voucherDate": "2026-12-15", "lines": [{"accountId": 6005001, "debit": "100"}, {"accountId": 6005002, "credit": "90"}]},
    )
    check("unbalanced voucher rejected", bad.get("ok") is False and "不平衡" in bad.get("error", ""), str(bad)[:120])
    _, bad_ur = call(
        "/api/v1/erp/fin/vouchers?lang=ur",
        "POST",
        {"voucherDate": "2026-12-15", "lines": [{"accountId": 6005001, "debit": "100"}, {"accountId": 6005002, "credit": "90"}]},
    )
    check("localized error (ur)", bad_ur.get("ok") is False and bad_ur.get("error", "").startswith("ڈیبٹ"), str(bad_ur)[:120])
    _, created = call(
        "/api/v1/erp/fin/vouchers",
        "POST",
        {
            "voucherDate": "2026-12-15",
            "remark": "API smoke test voucher",
            "lines": [
                {"accountId": 6005001, "debit": "100.00", "summary": "cash in"},
                {"accountId": 6005002, "credit": "100.00", "summary": "bank out"},
            ],
        },
    )
    check("create draft voucher", created.get("ok") is True and created["data"]["status"] == "DRAFT", str(created)[:160])
    voucher_id = created["data"]["voucher_id"]
    _, updated = call(
        f"/api/v1/erp/fin/vouchers/{voucher_id}",
        "PUT",
        {
            "voucherDate": "2026-12-15",
            "remark": "API smoke test voucher v2",
            "lines": [
                {"accountId": 6005001, "debit": "120.50", "summary": "cash in"},
                {"accountId": 6005002, "credit": "120.50", "summary": "bank out"},
            ],
        },
    )
    check("update draft voucher", updated.get("ok") is True and float(updated["data"]["total_debit"]) == 120.5, str(updated)[:160])
    _, posted = call(f"/api/v1/erp/fin/vouchers/{voucher_id}/post", "POST")
    check("post voucher", posted.get("ok") is True and posted["data"]["status"] == "POSTED", str(posted)[:160])
    _, locked = call(
        f"/api/v1/erp/fin/vouchers/{voucher_id}",
        "PUT",
        {"voucherDate": "2026-12-15", "lines": [{"accountId": 6005001, "debit": "1"}, {"accountId": 6005002, "credit": "1"}]},
    )
    check("posted voucher locked", locked.get("ok") is False, str(locked)[:120])
    _, deleted_posted = call(f"/api/v1/erp/fin/vouchers/{voucher_id}", "DELETE")
    check("delete posted rejected", deleted_posted.get("ok") is False, str(deleted_posted)[:120])
    _, unposted = call(f"/api/v1/erp/fin/vouchers/{voucher_id}/unpost", "POST")
    check("unpost voucher", unposted.get("ok") is True and unposted["data"]["status"] == "DRAFT", str(unposted)[:120])
    _, deleted = call(f"/api/v1/erp/fin/vouchers/{voucher_id}", "DELETE")
    check("delete draft voucher", deleted.get("ok") is True, str(deleted)[:120])

    print("== finance: receipt auto posting ==")
    _, receipt = call(
        "/api/v1/erp/fin/receipts",
        "POST",
        {"direction": "AR", "clientId": 1, "amount": "88.80", "receiptDate": "2026-12-16", "receiptType": "BANK", "remark": "API smoke test receipt"},
    )
    check("create AR receipt", receipt.get("ok") is True and receipt["data"]["voucherNo"], str(receipt)[:200])
    if receipt.get("ok"):
        check("receipt no format", receipt["data"]["receipt_no"].startswith("RC20261216") and len(receipt["data"]["receipt_no"]) == 14, receipt["data"]["receipt_no"])
        _, voucher = call(f"/api/v1/erp/fin/vouchers/{receipt['data']['voucherId']}?lang=en")
        lines = voucher["data"]["lines"]
        check(
            "receipt voucher posted & lines",
            voucher["data"]["status"] == "POSTED"
            and lines[0]["account_code"] == "1002" and float(lines[0]["debit"]) == 88.8
            and lines[1]["account_code"] == "1122" and float(lines[1]["credit"]) == 88.8,
            str(lines)[:240],
        )

    print("== generic CRUD over metadata ==")
    _, meta = call("/api/v1/meta/tables?lang=en")
    tables = meta["data"]
    check("meta lists all public tables", len(tables) >= 639, str(len(tables)))
    _, detail = call("/api/v1/meta/tables/gl_voucher?lang=fr")
    check("meta detail localized", detail["data"]["label"] == "Pièces comptables" and detail["data"]["primaryKey"] == ["voucher_id"], str(detail)[:160])
    smoke_code = "C-SMOKE-" + str(int(time.time()))[-8:]
    _, client = call("/api/v1/generic/bd_client", "POST", {"client_code": smoke_code, "client_name": "Smoke Test Client", "email": "smoke@example.com"})
    check("generic create", client.get("ok") is True and client["data"].get("client_id"), str(client)[:160])
    client_id = client["data"]["client_id"] if client.get("ok") else None
    if client_id:
        _, upd = call(f"/api/v1/generic/bd_client/{client_id}", "PUT", {"client_name": "Smoke Test Client Updated"})
        check("generic update", upd.get("ok") is True and upd["data"]["client_name"] == "Smoke Test Client Updated", str(upd)[:160])
        _, lst = call(f"/api/v1/generic/bd_client?keyword={smoke_code}&page=1&pageSize=5")
        check("generic list + keyword", lst.get("ok") is True and lst["data"]["total"] == 1, str(lst)[:160])
        _, rem = call(f"/api/v1/generic/bd_client/{client_id}", "DELETE")
        check("generic soft delete", rem.get("ok") is True, str(rem)[:120])
    _, db_err = call("/api/v1/generic/does_not_exist?lang=bn")
    check("generic localized 404/400 (bn)", db_err.get("ok") is False and db_err.get("error") == "টেবিল পাওয়া যায়নি", str(db_err)[:120])

    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 1 if FAILED else 0


if __name__ == "__main__":
    sys.exit(main())
