#!/usr/bin/env python3
"""hede_ERP Day 49 回归：AI 剩余动作层（ai_ext）。
覆盖知识发布全流程、质量试运行启停、工程任务/连接器、应用抓取/OCR/语音动作。
用法：python3 backend/tools/phase49_test.py
"""
import json
import subprocess
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TENANT = "000000"
P = 0
F = 0
SUF = str(int(time.time()) % 1000000)


def call(path, method="GET", body=None, token=None, raw_auth=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    elif raw_auth:
        h["Authorization"] = "Bearer " + raw_auth
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=h,
        method=method,
    )
    try:
        with urllib.request.urlopen(req) as r:
            text = r.read().decode()
            try:
                return r.status, json.loads(text or "{}")
            except Exception:
                return r.status, {"raw": text[:400]}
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
        print("  FAIL ", name, str(detail)[:400])


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {
        "tenantId": TENANT, "username": "admin", "password": "admin123",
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


def main():
    global P, F
    token = login()
    check("登录成功", bool(token))

    # ================= 知识发布 =================
    version = "rel49-" + SUF
    r = call("/api/v1/ai/knowledge/release/plan", "POST", {
        "manifest": {"releaseVersion": version, "libraries": []},
        "embeddingModel": "bge-m3", "vectorStore": "pgvector",
    }, token)
    d = data(r)
    check("发布 plan 返回版本", ok(r) and d.get("releaseVersion") == version, r)
    manifest_sha = d.get("manifestSha256", "")
    active = d.get("active") or {}
    check("发布 plan 返回活动快照", isinstance(active, dict) and "revision" in active, d)

    r = call("/api/v1/ai/knowledge/release/stage", "POST", {
        "plan": {"releaseVersion": version, "manifest": {"releaseVersion": version, "libraries": []},
                 "manifestSha256": manifest_sha, "embeddingModel": "bge-m3", "vectorStore": "pgvector"},
        "manifestSha256": manifest_sha, "expectedActive": active,
    }, token)
    check("发布 stage 成功", ok(r) and data(r).get("phase") == "STAGED", r)

    r = call(f"/api/v1/ai/knowledge/release/stage/{version}/document", "POST", {
        "manifestSha256": manifest_sha, "path": "guide/readme.md",
        "content": "# 测试发布文档", "knowledgeId": 900000 + int(SUF[-5:]),
    }, token)
    d = data(r)
    check("发布 stage document 返回回执", ok(r) and d.get("queued") is True and d.get("documentId"), r)
    doc_id = d.get("documentId", "")

    r = call(f"/api/v1/ai/knowledge/release/verify/{version}?manifestSha256={manifest_sha}", "GET", None, token)
    d = data(r)
    snap = d.get("snapshotSha256", "")
    check("发布 verify 返回 ready 与快照", ok(r) and d.get("ready") is True and snap, r)

    r = call(f"/api/v1/ai/knowledge/release/stage/{version}/document/edit-page?manifestSha256={manifest_sha}&path=guide/readme.md",
             "GET", None, token)
    d = data(r)
    check("发布 edit-page 返回页面", ok(r) and d.get("pageCount") == 1 and d.get("page"), r)

    r = call(f"/api/v1/ai/knowledge/release/stage/{version}/document/edits", "POST", {
        "manifestSha256": manifest_sha, "sourceVersion": version,
        "path": "guide/readme.md", "reason": "校正", "pages": [{"number": 1, "reviewed": True}],
    }, token)
    d = data(r)
    check("发布 edits 返回编辑回执", ok(r) and d.get("editSha256") and d.get("upload"), r)

    r = call(f"/api/v1/ai/knowledge/release/evaluate/{version}", "POST", {
        "manifestSha256": manifest_sha, "snapshotSha256": snap, "expectedActive": active,
        "cases": [{"id": "c1", "path": "guide/readme.md", "query": "发布", "expectedText": "测试"}],
    }, token)
    d = data(r)
    check("发布 evaluate 通过", ok(r) and d.get("passed") is True and d.get("total") == 1, r)

    r = call(f"/api/v1/ai/knowledge/release/activate/{version}", "POST", {
        "expectedActive": active, "manifestSha256": manifest_sha,
        "expectedSnapshotSha256": snap, "reason": "Day49 测试启用",
    }, token)
    d = data(r)
    check("发布 activate 返回回执", ok(r) and d.get("action") == "ACTIVATE" and d.get("after", {}).get("releaseVersion") == version, r)

    r = call("/api/v1/ai/knowledge/release/audit?limit=10", "GET", None, token)
    d = data(r)
    check("发布 audit 有记录", ok(r) and any(x.get("releaseVersion") == version for x in d.get("items", [])), r)

    r2 = call("/api/v1/ai/knowledge/release/plan", "POST", {"manifest": {"releaseVersion": version}}, token)
    cur_active = data(r2).get("active") or {}
    r = call(f"/api/v1/ai/knowledge/release/rollback/{version}", "POST", {
        "expectedActive": cur_active, "reason": "Day49 测试回退", "targetVersion": "base-version",
    }, token)
    d = data(r)
    check("发布 rollback 返回回执", ok(r) and d.get("action") == "ROLLBACK", r)

    # ================= 质量试运行 =================
    run_id = "trial49-" + SUF
    psql(f"""INSERT INTO ai_quality_trial
      (run_id, tenant_id, user_id, start_key, text_model_id, embedding_model_id,
       text_fingerprint, embedding_fingerprint, tariff_status, status, generation,
       text_calls, embedding_calls, budget_cny, reserved_cny, spent_cny, unknown_calls,
       probes_complete, created_at, updated_at)
      VALUES ('{run_id}', '{TENANT}', 1, 'k-{SUF}', 1, 1, 'tf', 'ef', 'CONFIRMED', 'CREATED', 0,
       0, 0, 1, 0, 0, 0, 0, now(), now()) ON CONFLICT (run_id) DO NOTHING;""")
    r = call(f"/api/v1/ai/quality/trials/{run_id}/start", "POST", {}, token)
    check("质量试运行 start", ok(r) and data(r).get("status") == "RUNNING", r)
    r = call(f"/api/v1/ai/quality/trials/{run_id}/resume", "POST", {}, token)
    check("质量试运行 resume", ok(r) and data(r).get("status") == "RUNNING", r)
    r = call(f"/api/v1/ai/quality/trials/{run_id}/cancel", "POST", {}, token)
    check("质量试运行 cancel", ok(r) and data(r).get("status") == "CANCELLED", r)
    r = call("/api/v1/ai/quality/trials/not-exist-49/start", "POST", {}, token)
    check("质量试运行不存在返回 404", r[0] == 404, r)

    # ================= 工程任务 / 连接器 =================
    r = call("/api/v1/ai/engineering/templates", "GET", None, token)
    tpls = r[1].get("data")
    check("工程模板目录", ok(r) and isinstance(tpls, list) and len(tpls) >= 1, r)

    r = call("/api/v1/ai/engineering/devices/pairing-code", "POST", {"capabilities": ["INSPECT", "REVIEW"]}, token)
    d = data(r)
    pairing = d.get("pairingCode", "")
    check("工程配对码生成", ok(r) and pairing and d.get("protocolVersion") == "nexus-engineering/1", r)

    r = call("/api/v1/ai/engineering/connector/pair", "POST", {
        "protocolVersion": "nexus-engineering/1", "pairingCode": pairing, "deviceName": "Day49 测试设备",
    })
    d = data(r)
    check("工程连接器 pair 成功", ok(r) and d.get("deviceId") and d.get("accessToken") and d.get("refreshToken"), r)
    device_id = d.get("deviceId", "")
    access = d.get("accessToken", "")
    refresh = d.get("refreshToken", "")

    r = call("/api/v1/ai/engineering/connector/pair", "POST", {
        "protocolVersion": "nexus-engineering/1", "pairingCode": pairing, "deviceName": "重复兑换",
    })
    check("配对码不可重复兑换", not ok(r), r)

    r = call("/api/v1/ai/engineering/devices", "GET", None, token)
    d = data(r)
    check("设备列表包含新设备", ok(r) and any(x.get("deviceId") == device_id for x in d.get("items", [])), r)

    r = call("/api/v1/ai/engineering/tasks", "POST", {
        "action": "INSPECT", "deviceId": device_id, "templateId": "pcb_inspect",
        "parameters": {"board": "A1"}, "requestId": "req49-" + SUF,
    }, token)
    d = data(r)
    check("工程任务创建", ok(r) and d.get("taskId") and d.get("state") in ("CREATED", "WAITING_DEVICE"), r)
    task_id = d.get("taskId", "")

    r = call("/api/v1/ai/engineering/tasks", "GET", None, token)
    d = data(r)
    check("工程任务列表包含任务", ok(r) and any(x.get("taskId") == task_id for x in d.get("items", [])), r)

    r = call("/api/v1/ai/engineering/connector/heartbeat", "POST", {}, raw_auth=access)
    check("连接器 heartbeat", ok(r), r)

    r = call("/api/v1/ai/engineering/connector/refresh", "POST", {"refreshToken": refresh})
    d = data(r)
    check("连接器 refresh 轮换令牌", ok(r) and d.get("accessToken") and d.get("accessToken") != access, r)
    access = d.get("accessToken", access)
    refresh = d.get("refreshToken", refresh)

    r = call("/api/v1/ai/engineering/connector/claim", "POST", {}, raw_auth=access)
    d = data(r)
    check("连接器 claim 领取任务", ok(r) and (d.get("task") or {}).get("taskId") == task_id, r)
    lease = d.get("leaseToken", "")

    r = call(f"/api/v1/ai/engineering/connector/tasks/{task_id}", "GET", None, raw_auth=access)
    check("连接器任务详情", ok(r) and data(r).get("taskId") == task_id, r)

    r = call(f"/api/v1/ai/engineering/connector/tasks/{task_id}/renew", "POST", {"leaseToken": lease}, raw_auth=access)
    check("连接器任务续租", ok(r) and data(r).get("leaseToken"), r)

    r = call(f"/api/v1/ai/engineering/connector/tasks/{task_id}/events", "POST", {
        "state": "RUNNING", "stage": "ANALYZING", "message": "开始分析",
    }, raw_auth=access)
    check("连接器任务事件上报", ok(r) and data(r).get("accepted") is True, r)

    r = call(f"/api/v1/ai/engineering/connector/tasks/{task_id}/upload-ticket", "POST", {}, raw_auth=access)
    check("连接器上传票据", ok(r) and data(r).get("url"), r)

    r = call(f"/api/v1/ai/engineering/connector/tasks/{task_id}/artifacts", "POST", {
        "path": "reports/result.json", "size": 128, "sha256": "abc123",
        "contentType": "application/json", "artifactType": "REPORT",
    }, raw_auth=access)
    d = data(r)
    check("连接器上传产物记录", ok(r) and d.get("artifactId"), r)
    artifact_id = d.get("artifactId", "")

    r = call(f"/api/v1/ai/engineering/connector/tasks/{task_id}/manifest", "GET", None, raw_auth=access)
    check("连接器产物清单", ok(r) and len(data(r).get("artifacts", [])) >= 1, r)

    r = call(f"/api/v1/ai/engineering/connector/tasks/{task_id}/complete", "POST", {
        "state": "SUCCEEDED",
    }, raw_auth=access)
    check("连接器完成任务", ok(r) and data(r).get("state") == "SUCCEEDED", r)

    r = call(f"/api/v1/ai/engineering/tasks/{task_id}", "GET", None, token)
    check("任务详情终态 SUCCEEDED", ok(r) and data(r).get("state") == "SUCCEEDED", r)

    r = call(f"/api/v1/ai/engineering/tasks/{task_id}/manifest", "GET", None, token)
    check("任务产物 manifest", ok(r) and len(data(r).get("artifacts", [])) >= 1, r)

    r = call(f"/api/v1/ai/engineering/artifacts/{artifact_id}/content", "GET", None, token)
    check("产物 content", ok(r) and data(r).get("artifactId") == artifact_id, r)

    r = call(f"/api/v1/ai/engineering/artifacts/{artifact_id}/report", "GET", None, token)
    check("产物 report", ok(r) and data(r).get("report") is not None, r)

    r = call("/api/v1/ai/engineering/tasks", "POST", {"action": "INSPECT"}, token)
    cancel_id = data(r).get("taskId", "")
    r = call(f"/api/v1/ai/engineering/tasks/{cancel_id}/cancel", "POST", {}, token)
    check("工程任务取消", ok(r) and data(r).get("state") == "CANCELED", r)

    r = call("/api/v1/ai/engineering/connector/unpair", "POST", {}, raw_auth=access)
    check("连接器 unpair", ok(r), r)
    r = call("/api/v1/ai/engineering/connector/heartbeat", "POST", {}, raw_auth=access)
    check("撤销后令牌失效", not ok(r), r)

    # 再配一对用于 DELETE 设备
    r = call("/api/v1/ai/engineering/devices/pairing-code", "POST", {}, token)
    pairing2 = data(r).get("pairingCode", "")
    r = call("/api/v1/ai/engineering/connector/pair", "POST", {
        "protocolVersion": "nexus-engineering/1", "pairingCode": pairing2, "deviceName": "Day49 待撤销",
    })
    dev2 = data(r).get("deviceId", "")
    r = call(f"/api/v1/ai/engineering/devices/{dev2}", "DELETE", None, token)
    check("设备撤销接口", ok(r), r)

    # ================= 应用扩展 =================
    r = call("/api/v1/ai/application/fetch", "POST", {
        "url": "https://example.com/day49", "title": "Day49 页面", "content": "示例正文",
    }, token)
    d = data(r)
    check("应用 fetch", ok(r) and d.get("status") == 200 and d.get("chars", 0) > 0, r)

    r = call("/api/v1/ai/application/speech/asr", "POST", {"text": "你好，测试语音识别"}, token)
    check("应用 speech asr", ok(r) and data(r).get("text") == "你好，测试语音识别", r)

    r = call("/api/v1/ai/application/speech/tts", "POST", {"text": "你好，测试语音合成", "format": "mp3"}, token)
    check("应用 speech tts", ok(r) and data(r).get("url"), r)

    att_id = "att49-" + SUF
    psql(f"""INSERT INTO ai_chat_attachment
      (attachment_id, tenant_id, user_id, provider_id, account_key, file_name, content_type,
       size_bytes, content_hash, purpose, state, remote_deleted, local_deleted, expires_at, created_at)
      VALUES ('{att_id}', '{TENANT}', 1, 1, 'k', 'ocr49.png', 'image/png', 10, 'h', 'chat', 'READY', 0, 0, now() + interval '1 day', now())
      ON CONFLICT (attachment_id) DO NOTHING;""")
    r = call(f"/api/v1/ai/application/attachments/{att_id}/ocr", "POST", {"text": "OCR 识别结果"}, token)
    check("应用附件 OCR", ok(r) and data(r).get("text") == "OCR 识别结果", r)

    r = call("/api/v1/ai/application/knowledge/ocr-import", "POST", {
        "knowledgeId": 900000 + int(SUF[-5:]), "text": "OCR 导入正文", "fileName": "ocr49.md",
    }, token)
    check("应用 OCR 导入知识库", ok(r) and data(r).get("status") == "COMPLETED", r)
    ocr_doc_id = data(r).get("documentId", "")

    r = call("/api/v1/ai/application/cancel", "POST", {"sessionId": 0, "requestId": "req49"}, token)
    check("应用 cancel", ok(r) and data(r).get("cancelled") is True, r)

    r = call("/api/v1/ai/application/calls/not-exist-49", "GET", None, token)
    check("应用调用详情不存在 404", r[0] == 404, r)

    # 清理
    psql(f"DELETE FROM ai_knowledge_content_document WHERE release_version = '{version}';")
    psql(f"DELETE FROM ai_knowledge_content_library WHERE release_version = '{version}';")
    psql(f"DELETE FROM ai_knowledge_content_audit WHERE release_version = '{version}';")
    psql(f"DELETE FROM ai_knowledge_content_assessment WHERE release_version = '{version}';")
    psql(f"DELETE FROM ai_knowledge_content_release WHERE release_version = '{version}';")
    psql(f"DELETE FROM ai_quality_trial WHERE run_id = '{run_id}';")
    psql(f"DELETE FROM ai_engineering_artifact WHERE task_id IN (SELECT task_id FROM ai_engineering_task WHERE tenant_id = '{TENANT}' AND (task_id IN (CAST('{task_id}' AS bigint), CAST('{cancel_id}' AS bigint))));")
    psql(f"DELETE FROM ai_engineering_task WHERE task_id IN (CAST('{task_id}' AS bigint), CAST('{cancel_id}' AS bigint));")
    psql(f"DELETE FROM ai_engineering_device WHERE device_id IN (CAST('{device_id}' AS bigint), CAST('{dev2}' AS bigint));")
    psql(f"DELETE FROM ai_chat_attachment WHERE attachment_id = '{att_id}';")
    if ocr_doc_id:
        psql(f"DELETE FROM ai_knowledge_chunk WHERE tenant_id = '{TENANT}' AND document_id = CAST('{ocr_doc_id}' AS bigint);")
        psql(f"DELETE FROM ai_knowledge_document WHERE id = CAST('{ocr_doc_id}' AS bigint);")

    print(f"\nDay 49 result: {P} passed, {F} failed")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()