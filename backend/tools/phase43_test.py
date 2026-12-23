#!/usr/bin/env python3
"""hede_ERP Day 43 回归：IM 核心动作（im_core）+ 系统自动编码/缓存/日志清理/协议（sys_core）。
用法：python3 backend/tools/phase43_test.py
"""
import json
import subprocess
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)


def call(path, method="GET", body=None, token=None, raw=False):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=h,
        method=method,
    )
    try:
        with urllib.request.urlopen(req) as r:
            data = r.read()
            return r.status, (data if raw else json.loads(data.decode() or "{}"))
    except urllib.error.HTTPError as e:
        text = e.read().decode()
        try:
            return e.code, json.loads(text)
        except Exception:
            return e.code, {"raw": text[:400]}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:340])


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {
        "tenantId": "000000", "username": "admin", "password": "admin123",
        "code": d.get("debugCode"), "uuid": d.get("uuid"),
    })
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["/opt/homebrew/bin/psql", DB, "-Atq", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def ok(r):
    return r[0] == 200 and (r[1].get("ok") is True or r[1].get("code") == 200)


def data(r):
    v = r[1].get("data")
    return v if isinstance(v, dict) else {}


def items(r):
    v = r[1].get("data")
    if isinstance(v, list):
        return v
    if isinstance(v, dict):
        for k in ("items", "list", "rows", "records"):
            if isinstance(v.get(k), list):
                return v[k]
    return []


def cleanup():
    ADMIN = int(psql("SELECT user_id FROM sys_user WHERE tenant_id='000000' AND user_name='admin' LIMIT 1") or 1)
    PEER_RAW = psql(f"SELECT user_id FROM sys_user WHERE tenant_id='000000' AND user_id <> {ADMIN} AND COALESCE(del_flag,'0')='0' ORDER BY user_id LIMIT 1")
    PEER = int(PEER_RAW) if PEER_RAW else 2
    psql(
        f"DELETE FROM im_message WHERE tenant_id='000000' AND (content LIKE '%{SUF}%' OR client_msg_id LIKE '%{SUF}%' OR content LIKE '%friend{SUF}%');"
        f"DELETE FROM sys_user_notification WHERE tenant_id='000000' AND (title LIKE '%{SUF}%' OR content LIKE '%{SUF}%');"
        f"DELETE FROM im_group_member WHERE tenant_id='000000' AND group_id IN (SELECT group_id FROM im_group WHERE group_name LIKE '%{SUF}%');"
        f"DELETE FROM im_group WHERE tenant_id='000000' AND group_name LIKE '%{SUF}%';"
        f"DELETE FROM im_friend WHERE tenant_id='000000' AND (user_id={ADMIN} OR friend_user_id={ADMIN}) AND (user_id={PEER} OR friend_user_id={PEER});"
        f"DELETE FROM im_conversation_setting WHERE tenant_id='000000' AND user_id=1 AND target_id=2;"
        f"DELETE FROM im_favorite WHERE tenant_id='000000' AND content_snippet LIKE '%{SUF}%';"
        f"DELETE FROM app_user_agreement WHERE tenant_id='000000' AND agreement_key='test-agree-{SUF}';"
        f"DELETE FROM sys_auto_code_part WHERE tenant_id='000000' AND rule_id IN (SELECT rule_id FROM sys_auto_code_rule WHERE rule_code='T43{SUF}');"
        f"DELETE FROM sys_auto_code_result WHERE tenant_id='000000' AND rule_id IN (SELECT rule_id FROM sys_auto_code_rule WHERE rule_code='T43{SUF}');"
        f"DELETE FROM sys_auto_code_rule WHERE tenant_id='000000' AND rule_code='T43{SUF}';"
    )


def main():
    global P, F
    print("== Day 43：IM 核心动作 + 系统自动编码/缓存/日志/协议回归 ==")
    cleanup()
    token = login()
    check("admin 登录", bool(token))
    if not token:
        return

    admin_id = int(psql("SELECT user_id FROM sys_user WHERE tenant_id='000000' AND user_name='admin' LIMIT 1") or 1)
    peer_raw = psql(f"SELECT user_id FROM sys_user WHERE tenant_id='000000' AND user_id <> {admin_id} AND COALESCE(del_flag,'0')='0' ORDER BY user_id LIMIT 1")
    peer = int(peer_raw) if peer_raw else 2

    # ---------- IM 好友申请 ----------
    check("好友申请发送", ok(call("/api/v1/im/app/friend/request/send", "POST",
                                  {"toUserId": peer, "message": f"friend{SUF}"}, token)), "")
    sent = call("/api/v1/im/app/friend/request/sent", token=token)
    check("好友申请已发列表", ok(sent) and any(str(peer) in json.dumps(x) for x in items(sent)), sent)
    chk = call(f"/api/v1/im/app/friend/request/check?toUserId={peer}", token=token)
    check("好友申请检查", ok(chk) and chk[1].get("data") is True, chk)

    # 管理员的待处理申请（由 peer 发出，直接造一条通知验证 received / handle）
    fmid = int(psql(
        "INSERT INTO im_message (message_id, tenant_id, from_user_id, to_user_id, content, msg_type, is_read, revoked, create_time, update_time) "
        f"VALUES ((SELECT COALESCE(MAX(message_id),0)+1 FROM im_message), '000000', {peer}, {admin_id}, "
        f"'{{\"requestMessage\":\"friend{SUF}\",\"status\":\"pending\"}}', 'friend_request', '0', '0', NOW(), NOW()) RETURNING message_id"
    ) or "0")
    nid = int(psql(
        "INSERT INTO sys_user_notification (notification_id, tenant_id, user_id, category, ref_type, ref_id, title, content, read_flag, ext_json, create_time) "
        f"VALUES ((SELECT COALESCE(MAX(notification_id),0)+1 FROM sys_user_notification), '000000', {admin_id}, 'im_friend_request', 'friend_request', '{peer}', "
        f"'好友申请{SUF}', 'friend{SUF}', '0', '{{\"fromUserId\":\"{peer}\",\"toUserId\":\"{admin_id}\",\"status\":\"sent\",\"messageId\":\"{fmid}\"}}', NOW()) "
        "RETURNING notification_id"
    ) or "0")
    recv = call("/api/v1/im/app/friend/request/received", token=token)
    check("好友申请收到列表", ok(recv) and any(int(x.get("notificationId", 0)) == nid for x in items(recv)), recv)
    unc = call("/api/v1/im/app/friend/request/unhandled-count", token=token)
    check("好友申请未处理数", ok(unc) and int(unc[1].get("data") or 0) >= 1, unc)
    handle = call("/api/v1/im/app/friend/request/handle", "POST", {"notificationId": nid, "accept": True}, token)
    check("好友申请通过", ok(handle), handle)
    friend_cnt = psql(f"SELECT COUNT(*) FROM im_friend WHERE tenant_id='000000' AND user_id={admin_id} AND friend_user_id={peer}")
    check("好友关系落库", friend_cnt and int(friend_cnt) >= 1, friend_cnt)
    fl = call("/api/v1/im/app/friend/list", token=token)
    check("好友列表", ok(fl), fl)

    # ---------- IM 私聊消息 ----------
    cid = f"c-{SUF}"
    r = call("/api/v1/im/app/message/send", "POST",
             {"toUserId": peer, "content": f"hello {SUF}", "clientMsgId": cid}, token)
    mid = r[1].get("data")
    check("私聊发送", ok(r) and mid, r)
    r2 = call("/api/v1/im/app/message/send", "POST",
              {"toUserId": peer, "content": f"hello {SUF}", "clientMsgId": cid}, token)
    check("私聊幂等（同 clientMsgId）", ok(r2) and str(r2[1].get("data")) == str(mid), r2)

    conv = call("/api/v1/im/chat/conversations", token=token)
    check("会话列表", ok(conv) and any(str(peer) in json.dumps(x) for x in items(conv)), conv)
    srch = call(f"/api/v1/im/app/messages/search?keyword={SUF}", token=token)
    check("消息搜索", ok(srch) and any(SUF in json.dumps(x) for x in items(srch)), srch)
    sync = call("/api/v1/im/app/messages/sync?sinceMessageId=0", token=token)
    check("消息同步", ok(sync), sync)

    fwd = call("/api/v1/im/app/message/forward", "POST", {"messageId": int(mid), "toUserId": peer}, token)
    check("消息转发", ok(fwd), fwd)
    rev = call("/api/v1/im/app/message/revoke", "POST", {"messageId": int(mid)}, token)
    check("消息撤回", ok(rev), rev)
    rv = psql(f"SELECT COALESCE(revoked,'0') FROM im_message WHERE message_id={int(mid)}")
    check("撤回状态落库", rv == "1", rv)

    # 接收方（admin）未读，用 SQL 造一条 peer -> admin 的消息
    inbox_id = int(psql(
        "INSERT INTO im_message (message_id, tenant_id, from_user_id, to_user_id, content, msg_type, is_read, revoked, create_time, update_time) "
        f"VALUES ((SELECT COALESCE(MAX(message_id),0)+1 FROM im_message), '000000', {peer}, {admin_id}, 'inbox-{SUF}', 'text', '0', '0', NOW(), NOW()) RETURNING message_id"
    ) or "0")
    uc = call("/api/v1/im/app/message/unread-count", token=token)
    check("未读数", ok(uc) and int(uc[1].get("data") or 0) >= 1, uc)
    ul = call("/api/v1/im/app/message/unread", token=token)
    check("未读列表", ok(ul) and any(int(x.get("messageId", 0)) == inbox_id for x in items(ul)), ul)
    rt = call("/api/v1/im/app/message/read-through", "POST", {"chatType": "private", "targetId": peer}, token)
    check("已读穿透", ok(rt), rt)
    rv2 = psql(f"SELECT COALESCE(is_read,'0') FROM im_message WHERE message_id={inbox_id}")
    check("已读状态落库", rv2 == "1", rv2)

    # ---------- IM 群组 ----------
    g = call("/api/v1/im/app/group/create", "POST",
             {"groupName": f"测试群{SUF}", "memberUserIds": [peer], "description": f"desc{SUF}"}, token)
    gid = g[1].get("data")
    check("建群", ok(g) and gid, g)
    gl = call("/api/v1/im/app/group/list", token=token)
    check("群列表", ok(gl) and any(int(x.get("groupId", 0)) == int(gid) for x in items(gl)), gl)
    gi = call(f"/api/v1/im/app/group/info?groupId={gid}", token=token)
    check("群信息", ok(gi), gi)
    gm = call(f"/api/v1/im/app/group/members?groupId={gid}", token=token)
    check("群成员", ok(gm) and len(items(gm)) >= 2, gm)
    addm = call("/api/v1/im/app/group/add-members", "POST", {"groupId": int(gid), "memberUserIds": [admin_id]}, token)
    check("加成员(重复幂等)", ok(addm), addm)
    up = call("/api/v1/im/app/group/update", "POST", {"groupId": int(gid), "groupName": f"测试群改{SUF}"}, token)
    check("改群资料", ok(up), up)
    gs = call("/api/v1/im/app/message/send-group", "POST", {"groupId": int(gid), "content": f"gmsg {SUF}"}, token)
    check("群消息发送", ok(gs), gs)
    gr = call("/api/v1/im/app/message/read", "POST", {"chatType": "group", "targetId": int(gid)}, token)
    check("群消息已读", ok(gr), gr)
    rm = call("/api/v1/im/app/group/remove-member", "POST", {"groupId": int(gid), "userId": peer}, token)
    check("移除群成员", ok(rm), rm)
    # 会话设置：置顶/免打扰/查询/取消
    pin = call("/api/v1/im/app/conversation/pin", "POST", {"chatType": "private", "targetId": peer, "pinned": True}, token)
    check("会话置顶", ok(pin), pin)
    mute = call("/api/v1/im/app/conversation/mute", "POST", {"chatType": "private", "targetId": peer, "muted": True}, token)
    check("会话免打扰", ok(mute), mute)
    cs = call(f"/api/v1/im/app/conversation/settings?chatType=private&targetId={peer}", token=token)
    check("会话设置查询", ok(cs), cs)
    # 收藏
    fav = call("/api/v1/im/app/favorite/add", "POST", {"messageId": inbox_id}, token)
    check("收藏添加", ok(fav), fav)
    fls = call("/api/v1/im/app/favorite/list", token=token)
    check("收藏列表", ok(fls) and any(SUF in json.dumps(x) for x in items(fls)), fls)
    # 群解散
    dis = call("/api/v1/im/app/group/disband", "POST", {"groupId": int(gid)}, token)
    check("解散群", ok(dis), dis)

    # ---------- IM 通知 ----------
    np = call("/api/v1/im/notification/page?pageNum=1&pageSize=10", token=token)
    check("通知分页", ok(np), np)
    nr = call(f"/api/v1/im/notification/read/{nid}", "PUT", None, token)
    check("通知已读", ok(nr), nr)
    nra = call("/api/v1/im/notification/read/all", "PUT", None, token)
    check("通知全部已读", ok(nra), nra)
    nuc = call("/api/v1/im/notification/unread/count", token=token)
    check("通知未读数", ok(nuc), nuc)

    # ---------- 系统：自动编码 ----------
    rid = int(psql("SELECT COALESCE(MAX(rule_id),0)+1 FROM sys_auto_code_rule") or "1")
    rule_code = f"T43{SUF}"
    psql(
        "INSERT INTO sys_auto_code_rule (rule_id, tenant_id, rule_code, rule_name, max_length, is_padded, enable_flag, del_flag, create_time) "
        f"VALUES ({rid}, '000000', '{rule_code}', '测试规则{SUF}', 30, 'N', 'Y', '0', NOW());"
        "INSERT INTO sys_auto_code_part (part_id, tenant_id, rule_id, part_index, part_type, part_length, fix_character, del_flag, create_time) "
        f"VALUES ({rid*10+1}, '000000', {rid}, 1, 'FIXCHAR', 1, 'T', '0', NOW());"
        "INSERT INTO sys_auto_code_part (part_id, tenant_id, rule_id, part_index, part_type, part_length, date_format, del_flag, create_time) "
        f"VALUES ({rid*10+2}, '000000', {rid}, 2, 'NOWDATE', 8, 'yyyyMMdd', '0', NOW());"
        "INSERT INTO sys_auto_code_part (part_id, tenant_id, rule_id, part_index, part_type, part_length, seria_start_no, seria_step, cycle_flag, del_flag, create_time) "
        f"VALUES ({rid*10+3}, '000000', {rid}, 3, 'SERIALNO', 4, 1, 1, 'N', '0', NOW());"
    )
    pv = call(f"/api/v1/system/autocode/preview/{rule_code}", token=token)
    check("编码预览", ok(pv) and str(pv[1].get("data", "")).startswith("T"), pv)
    cnt0 = psql(f"SELECT COUNT(*) FROM sys_auto_code_result WHERE tenant_id='000000' AND rule_id={rid}")
    check("预览不落库", cnt0 == "0", cnt0)
    gen1 = call(f"/api/v1/system/autocode/get/{rule_code}", token=token)
    check("编码生成", ok(gen1) and str(gen1[1].get("data", "")).startswith("T"), gen1)
    check("首次生成=预览值+1号", ok(gen1) and gen1[1].get("data") == pv[1].get("data"), (pv, gen1))
    pv2 = call(f"/api/v1/system/autocode/preview/{rule_code}", token=token)
    check("预览返回下一个号", ok(pv2) and pv2[1].get("data") != pv[1].get("data"), (pv, pv2))
    serial_after_pv = psql(f"SELECT last_serial_no FROM sys_auto_code_result WHERE tenant_id='000000' AND rule_id={rid} ORDER BY code_id DESC LIMIT 1")
    check("预览不消耗流水号", serial_after_pv == "1", serial_after_pv)
    gen2 = call(f"/api/v1/system/autocode/get/{rule_code}", token=token)
    check("编码生成递增", ok(gen2) and gen2[1].get("data") == pv2[1].get("data"), (pv2, gen2))
    serial = psql(f"SELECT last_serial_no FROM sys_auto_code_result WHERE tenant_id='000000' AND rule_id={rid} ORDER BY code_id DESC LIMIT 1")
    check("流水号落库=2", serial == "2", serial)
    miss = call("/api/v1/system/autocode/get/NOT_EXIST_RULE", token=token)
    check("不存在规则报错", not ok(miss), miss)

    # ---------- 系统：缓存监控 / 日志清理 / 协议 ----------
    cache = call("/api/v1/monitor/cache", token=token)
    check("缓存监控", ok(cache) and "info" in data(cache), cache)
    unlock = call(f"/api/v1/monitor/logininfor/unlock/admin", token=token)
    check("登录解锁", ok(unlock), unlock)
    # 造一条登录日志与操作日志再按 id 删除
    l_id = int(psql(
        "INSERT INTO sys_logininfor (info_id, tenant_id, user_name, ipaddr, login_location, browser, os, status, msg, login_time) "
        f"VALUES ((SELECT COALESCE(MAX(info_id),0)+1 FROM sys_logininfor), '000000', 'admin', '127.0.0.1', '内网', 'test', 'test', '0', '测试{SUF}', NOW()) RETURNING info_id"
    ) or "0")
    if l_id:
        dl = call(f"/api/v1/monitor/logininfor/{l_id}", "DELETE", None, token)
        check("登录日志删除", ok(dl), dl)
    o_id = int(psql(
        "INSERT INTO sys_oper_log (oper_id, tenant_id, title, business_type, method, request_method, operator_type, oper_name, dept_name, oper_url, oper_ip, oper_param, json_result, status, oper_time) "
        f"VALUES ((SELECT COALESCE(MAX(oper_id),0)+1 FROM sys_oper_log), '000000', '测试{SUF}', 0, 'Test.method', 'POST', 0, 'admin', '', '/test', '127.0.0.1', '{{}}', '{{}}', 0, NOW()) RETURNING oper_id"
    ) or "0")
    if o_id:
        do = call(f"/api/v1/monitor/operlog/{o_id}", "DELETE", None, token)
        check("操作日志删除", ok(do), do)
    ag = call("/api/v1/app/agreement/agree", "POST", {"agreementKey": f"test-agree-{SUF}", "agreementVersion": "1.0"}, token)
    check("协议同意", ok(ag), ag)
    ag_row = psql(f"SELECT COUNT(*) FROM app_user_agreement WHERE tenant_id='000000' AND user_id={admin_id} AND agreement_key='test-agree-{SUF}'")
    check("协议同意落库", ag_row and int(ag_row) >= 1, ag_row)

    cleanup()
    print(f"\nRESULT: {P} passed, {F} failed")
    raise SystemExit(1 if F else 0)


if __name__ == "__main__":
    main()