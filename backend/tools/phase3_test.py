#!/usr/bin/env python3
"""hede_ERP Wave 0 接口验证：全局 JWT/RBAC 中间件、按钮级权限、翻译工作台、用户语言偏好、操作/登录日志。

前置：后端运行在 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true）、数据库已执行迁移 001~008。
用法：python3 backend/tools/phase3_test.py
"""
import json
import sys
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
P = 0
F = 0
ADMIN_TOKEN = None


def call(path, method="GET", body=None, headers=None, token=None):
    h = {"Content-Type": "application/json"}
    if token == "none":
        pass
    elif token:
        h["Authorization"] = "Bearer " + token
    elif ADMIN_TOKEN and not (headers or {}).get("Authorization"):
        h["Authorization"] = "Bearer " + ADMIN_TOKEN
    if headers:
        h.update(headers)
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(BASE + path, data=data, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        raw = e.read().decode()
        try:
            return e.code, json.loads(raw)
        except Exception:
            return e.code, {"raw": raw}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:280])


def login(username="admin", password="admin123", lang="zh"):
    _, c = call(f"/auth/code?lang={lang}", token="none")
    d = c["data"]
    _, r = call(
        f"/auth/login?lang={lang}",
        "POST",
        {"tenantId": "000000", "username": username, "password": password, "code": d["debugCode"], "uuid": d["uuid"]},
        token="none",
    )
    token = (r.get("data") or {}).get("access_token") if r.get("code") == 200 else None
    return token, r


def main():
    global ADMIN_TOKEN
    print("== 全局鉴权（未登录 401，公共接口放行） ==")
    for path in ["/api/v1/erp/fin/accounts", "/api/v1/system/users", "/api/v1/meta/tables", "/api/v1/generic/bd_client", "/getRouters", "/erp/so/orderheader/list"]:
        st, r = call(path, token="none")
        check(f"401 without token: {path}", st == 401 and r.get("ok") is False, (st, r))
    st, _ = call("/health", token="none")
    check("health public", st == 200)
    st, _ = call("/api/v1/i18n/locales", token="none")
    check("i18n locales public", st == 200)
    st, r = call("/api/v1/erp/fin/accounts?lang=en", token="none")
    check("401 localized (en)", st == 401 and "Not logged in" in (r.get("error") or ""), r)
    st, r = call("/api/v1/erp/fin/accounts?lang=ur", token="none")
    check("401 localized (ur)", st == 401 and any(0x0600 <= ord(c) <= 0x06FF for c in (r.get("error") or "")), r)

    print("== 登录与角色权限 ==")
    admin, _ = login("admin")
    ADMIN_TOKEN = admin
    buyer, _ = login("buyer")
    keeper, _ = login("keeper")
    finance, _ = login("finance")
    translator, _ = login("translator")
    check("5 demo accounts login", all([admin, buyer, keeper, finance, translator]))

    _, info_buyer = call("/system/user/getInfo", token=buyer)
    perms_buyer = info_buyer["data"]["permissions"]
    check("buyer has list+button perms", "pu:order:list" in perms_buyer and "pu:order:add" in perms_buyer and "pu:order:confirm" in perms_buyer, perms_buyer)
    check("buyer lacks finance perms", "fin:voucher:list" not in perms_buyer and "fin:voucher:post" not in perms_buyer, perms_buyer)
    _, info_keeper = call("/system/user/getInfo", token=keeper)
    perms_keeper = info_keeper["data"]["permissions"]
    check("keeper perms", "erp:issue:confirm" in perms_keeper and "prd:wo:complete" in perms_keeper and "pu:order:receive" in perms_keeper and "pu:order:add" not in perms_keeper, perms_keeper)
    _, info_fin = call("/system/user/getInfo", token=finance)
    check("finance perms", "fin:voucher:post" in info_fin["data"]["permissions"] and "fin:account:add" in info_fin["data"]["permissions"], info_fin["data"]["permissions"])
    _, info_tr = call("/system/user/getInfo", token=translator)
    check("translator role & perm", info_tr["data"]["roles"] == ["translator"] and "system:translation:manage" in info_tr["data"]["permissions"], info_tr["data"])

    print("== 模块级 RBAC ==")
    st, _ = call("/api/v1/erp/pu/orders", token=buyer)
    check("buyer -> purchase 200", st == 200)
    st, r = call("/api/v1/erp/fin/accounts?lang=en", token=buyer)
    check("buyer -> finance 403 localized", st == 403 and "permission" in (r.get("error") or "").lower(), (st, r))
    st, _ = call("/api/v1/erp/fin/accounts", "POST", {"accountCode": "x"}, token=buyer)
    check("buyer -> finance write 403", st == 403)
    st, _ = call("/api/v1/generic/bd_client?page=1&pageSize=1", token=buyer)
    check("buyer -> generic bd_client 200", st == 200)
    st, _ = call("/api/v1/generic/bd_bom?page=1&pageSize=1", token=buyer)
    check("buyer -> generic bd_bom 403", st == 403)
    st, _ = call("/api/v1/generic/gl_account?page=1&pageSize=1", token=buyer)
    check("buyer -> generic gl_account 403", st == 403)
    st, _ = call("/erp/so/orderheader/list?pageNum=1&pageSize=1", token=buyer)
    check("buyer -> legacy sales order 403", st == 403)
    st, _ = call("/api/v1/erp/wm/stock?page=1&pageSize=1", token=keeper)
    check("keeper -> stock 200", st == 200)
    st, _ = call("/api/v1/erp/wm/sales-issues?page=1&pageSize=1", token=keeper)
    check("keeper -> sales issues 200", st == 200)
    st, _ = call("/api/v1/erp/prd/work-orders?page=1&pageSize=1", token=keeper)
    check("keeper -> work orders 200", st == 200)
    st, _ = call("/api/v1/erp/fin/vouchers?page=1&pageSize=1", token=keeper)
    check("keeper -> finance 403", st == 403)
    st, _ = call("/api/v1/erp/fin/vouchers?page=1&pageSize=1", token=finance)
    check("finance -> vouchers 200", st == 200)
    st, _ = call("/api/v1/erp/pu/orders?page=1&pageSize=1", token=finance)
    check("finance -> purchase 403", st == 403)
    st, _ = call("/api/v1/erp/fin/vouchers?page=1&pageSize=1", token=admin)
    check("admin -> everything 200", st == 200)
    st, _ = call("/erp/bd/material/list?pageNum=1&pageSize=1", token=keeper)
    check("keeper -> legacy material 200", st == 200)

    print("== 翻译工作台权限与菜单 ==")
    _, tr_routers = call("/getRouters?lang=zh", token=translator)
    tr_groups = [x["path"] for x in tr_routers["data"]]
    tr_pages = [c["path"] for x in tr_routers["data"] for c in x.get("children", [])]
    check("translator routers", tr_groups == ["/index", "/system"] and tr_pages == ["/system/translations"], (tr_groups, tr_pages))
    st, _ = call("/api/v1/system/i18n/coverage", token=translator)
    check("translator -> i18n coverage 200", st == 200)
    st, _ = call("/api/v1/system/users", token=translator)
    check("translator -> system users 403", st == 403)
    st, _ = call("/api/v1/erp/fin/accounts", token=translator)
    check("translator -> finance 403", st == 403)

    print("== 翻译工作台：覆盖率 / 列表 / 编辑 ==")
    # 清理历史运行可能残留的临时词条，保证可重复运行
    call("/api/v1/system/i18n/entries?namespace=column&entityKey=wave0_tmp_col&locale=bn-BD", "DELETE")
    _, cov = call("/api/v1/system/i18n/coverage")
    data = cov["data"]
    ns = {item["namespace"]: item for item in data["namespaces"]}
    check("coverage 6 locales & namespaces", len(data["locales"]) == 6 and {"menu", "table", "column", "status", "account", "module"} <= set(ns.keys()), list(ns.keys()))
    check("coverage menu 187 keys x 6", ns["menu"]["keys"] == 187 and all(v == 187 for v in ns["menu"]["locales"].values()), ns["menu"])
    check("coverage totals equal per locale (no missing)", len(set(data["totals"].values())) == 1 and all(v == 0 for v in data["missing"].values()), (data["totals"], data["missing"]))
    base_total = data["entriesTotal"]
    base_keys = data["keyCount"]
    _, lst = call("/api/v1/system/i18n/entries?namespace=menu&keyword=%E9%87%87%E8%B4%AD%E8%AE%A2%E5%8D%95&page=1&pageSize=20")
    items = lst["data"]["items"]
    hit = [x for x in items if x["entityKey"] == "501"]
    check("entries search '采购订单' hits menu 501", len(hit) == 1 and hit[0]["texts"]["zh-CN"] == "采购订单" and hit[0]["texts"]["en-US"] == "Purchase Orders" and hit[0]["texts"]["ur-PK"], hit[:1])
    original_fr = hit[0]["texts"]["fr-FR"]
    st, r = call("/api/v1/system/i18n/entries?lang=zh", "PUT", {"namespace": "menu", "entityKey": "501", "locale": "fr-FR", "text": "Commandes d'achat (test)"})
    check("upsert existing translation", st == 200 and r["data"]["text"] == "Commandes d'achat (test)", r)
    _, lst2 = call("/api/v1/system/i18n/entries?namespace=menu&keyword=501")
    fr_now = [x for x in lst2["data"]["items"] if x["entityKey"] == "501"][0]["texts"]["fr-FR"]
    check("updated translation visible", fr_now == "Commandes d'achat (test)", fr_now)
    st, _ = call("/api/v1/system/i18n/entries", "PUT", {"namespace": "menu", "entityKey": "501", "locale": "fr-FR", "text": original_fr})
    check("restore translation", st == 200)
    # 新增缺失词条（仅 bn）→ 覆盖率出现缺失
    st, r = call("/api/v1/system/i18n/entries", "PUT", {"namespace": "column", "entityKey": "wave0_tmp_col", "locale": "bn-BD", "text": "পরীক্ষা কলাম"})
    check("upsert new key (bn only)", st == 200, r)
    _, cov2 = call("/api/v1/system/i18n/coverage")
    d2 = cov2["data"]
    check("coverage detects new key & missing", d2["entriesTotal"] == base_total + 1 and d2["keyCount"] == base_keys + 1 and d2["missing"]["zh-CN"] == 1 and d2["missing"]["bn-BD"] == 0, (d2["entriesTotal"], d2["keyCount"], d2["missing"]))
    _, lst3 = call("/api/v1/system/i18n/entries?namespace=column&keyword=wave0_tmp_col")
    row = lst3["data"]["items"][0]
    check("missing locale is null in list", row["texts"]["zh-CN"] is None and row["texts"]["bn-BD"] == "পরীক্ষা কলাম", row)
    st, r = call("/api/v1/system/i18n/entries?namespace=column&entityKey=wave0_tmp_col&locale=bn-BD", "DELETE")
    check("delete translation entry", st == 200 and r["data"]["deleted"] == 1, r)
    _, cov3 = call("/api/v1/system/i18n/coverage")
    check("coverage restored after delete", cov3["data"]["entriesTotal"] == base_total and cov3["data"]["keyCount"] == base_keys and all(v == 0 for v in cov3["data"]["missing"].values()), cov3["data"]["missing"])
    # 校验
    st, r = call("/api/v1/system/i18n/entries?lang=zh", "PUT", {"namespace": "column", "entityKey": "x", "locale": "zh-CN", "text": "  "})
    check("empty text rejected", st == 400 and "不能为空" in (r.get("error") or ""), r)
    st, r = call("/api/v1/system/i18n/entries", "PUT", {"namespace": "column", "entityKey": "x", "locale": "xx-YY", "text": "abc"})
    check("bad locale rejected", st == 400, r)
    st, r = call("/api/v1/system/i18n/entries", "PUT", {"namespace": "Bad-NS", "entityKey": "x", "locale": "zh-CN", "text": "abc"})
    check("bad namespace rejected", st == 400, r)
    st, r = call("/api/v1/system/i18n/entries", "PUT", {"namespace": "column", "entityKey": "x", "locale": "zh-CN", "text": "a" * 501})
    check("too long text rejected", st == 400, r)

    print("== 个人语言偏好 ==")
    st, r = call("/api/v1/system/profile/language", "PUT", {"lang": "en-US"}, token=buyer)
    check("buyer set lang en-US", st == 200 and r["data"]["lang"] == "en-US", r)
    _, info_b2 = call("/system/user/getInfo", token=buyer)
    check("getInfo returns saved lang", info_b2["data"]["user"].get("lang") == "en-US", info_b2["data"]["user"])
    st, r = call("/api/v1/system/profile/language?lang=zh", "PUT", {"lang": "xx"}, token=buyer)
    check("bad lang rejected localized", st == 400 and "语言" in (r.get("error") or ""), r)
    st, _ = call("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, token=buyer)
    check("buyer restore lang zh-CN", st == 200)
    st, r = call("/api/v1/system/profile/language", "PUT", {"lang": "ur"}, token=translator)
    check("translator set short lang ur", st == 200 and r["data"]["lang"] == "ur-PK", r)
    _, info_t2 = call("/system/user/getInfo", token=translator)
    check("translator lang ur-PK", info_t2["data"]["user"].get("lang") == "ur-PK", info_t2["data"]["user"])
    call("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, token=translator)

    print("== 操作日志 / 登录日志 ==")
    st, r = call("/api/v1/system/oper-logs?page=1&pageSize=5")
    logs = r["data"]
    check("oper logs recorded (>=3)", st == 200 and logs["total"] >= 3 and len(logs["items"]) >= 1, (st, logs.get("total")))
    top = logs["items"][0]
    check("oper log fields", top.get("request_method") in ("PUT", "POST", "DELETE") and top.get("oper_name") in ("admin", "buyer", "translator") and top.get("status") == 0 and top.get("oper_url"), top)
    _, r2 = call("/api/v1/system/oper-logs?keyword=i18n")
    check("oper logs keyword filter", r2["data"]["total"] >= 2 and all("i18n" in (x.get("oper_url") or "") or "i18n" in (x.get("title") or "") for x in r2["data"]["items"]), r2["data"]["total"])
    # 触发一次失败登录
    login("buyer", password="wrong-password")
    st, r = call("/api/v1/system/login-logs?page=1&pageSize=50")
    llogs = r["data"]
    statuses = {x["status"] for x in llogs["items"]}
    check("login logs have success & failure", st == 200 and llogs["total"] >= 6 and "0" in statuses and "1" in statuses, (llogs.get("total"), statuses))
    _, r3 = call("/api/v1/system/login-logs?keyword=translator")
    check("login logs keyword filter", r3["data"]["total"] >= 1 and all("translator" in (x.get("user_name") or "") for x in r3["data"]["items"]), r3["data"])
    st, _ = call("/api/v1/system/oper-logs", token=buyer)
    check("buyer -> oper logs 403", st == 403)
    st, _ = call("/api/v1/system/login-logs", token=translator)
    check("translator -> login logs 403", st == 403)

    print("== 菜单与按钮权限种子 ==")
    _, r = call("/api/v1/system/menus")
    menus = r["data"]
    buttons = [m for m in menus if m["menu_type"] == "F"]
    check("187 menus / 136 buttons", len(menus) == 187 and len(buttons) == 136, (len(menus), len(buttons)))
    check("button perms seeded", any(b["perms"] == "pu:order:add" and b["parent_id"] == 501 for b in buttons) and any(b["perms"] == "fin:voucher:post" and b["parent_id"] == 302 for b in buttons), [b["perms"] for b in buttons[:5]])
    _, roles = call("/api/v1/system/roles?page=1&pageSize=20")
    check("5 roles seeded", roles["data"]["total"] == 5 and any(x["role_key"] == "translator" for x in roles["data"]["items"]), roles["data"]["total"])
    _, users = call("/api/v1/system/users?page=1&pageSize=20")
    check("5 users seeded", users["data"]["total"] == 5 and any(x["user_name"] == "translator" for x in users["data"]["items"]), users["data"]["total"])

    print(f"\nRESULT: {P} passed, {F} failed")
    return 0 if F == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
