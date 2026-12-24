/* hede_ERP 专用交互页面：AI 工作流 / 流程看板 / 报表运行 / 追溯时间线 / 设备看板 */
(function (root) {
  "use strict";
  var esc = root.escapeHtml;

  function fmtTime(value) {
    if (!value) return "—";
    var text = String(value);
    return text.length > 16 ? text.slice(0, 16).replace("T", " ") : text;
  }

  function pretty(value) {
    if (value === null || value === undefined || value === "") return "—";
    if (typeof value === "string") {
      try { return JSON.stringify(JSON.parse(value), null, 2); } catch (e) { return value; }
    }
    return JSON.stringify(value, null, 2);
  }

  // ==================== AI 工作流可视化查看器（覆盖 /ai/flow） ====================
  async function renderAiFlow(container) {
    var flowsRes = await root.api("GET", "/api/v1/generic/ai_flow?page=1&pageSize=100");
    var flows = (flowsRes.data && flowsRes.data.items) || [];
    var instRes = await root.api("GET", "/api/v1/generic/ai_flow_instance?page=1&pageSize=30").catch(function () { return { data: {} }; });
    var instances = (instRes.data && instRes.data.items) || [];
    var activeTab = "flows";
    var activeId = flows.length ? flows[0].id : null;

    container.innerHTML =
      '<div class="page-head"><div><h1>AI 工作流</h1><p>流程定义结构可视化与运行实例查看；可切换表格视图维护原始字段。</p></div>' +
      '<div class="page-actions"><button type="button" class="btn" id="flow-refresh">刷新</button>' +
      '<button type="button" class="btn" id="flow-table">表格视图</button></div></div>' +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<button type="button" class="btn btn--sm" id="tab-flows">流程定义 (' + flows.length + ')</button>' +
      '<button type="button" class="btn btn--sm" id="tab-instances">运行实例 (' + instances.length + ')</button>' +
      '</div></div><div class="flow-shell" id="flow-body"></div></section>';

    var body = container.querySelector("#flow-body");

    function flavorTag(value) {
      var text = String(value || "").toUpperCase();
      var cls = /RUN|ACTIVE|SUCCESS|COMPLETE/.test(text) ? "tag--ok" : /FAIL|ERROR|CANCEL/.test(text) ? "tag--danger" : "tag--warn";
      return '<span class="tag ' + cls + '">' + esc(text || "UNKNOWN") + "</span>";
    }

    function renderFlows() {
      if (!flows.length) {
        body.innerHTML = '<div class="empty">暂无 AI 工作流定义，可切换到表格视图新增。</div>';
        return;
      }
      var current = flows.filter(function (f) { return String(f.id) === String(activeId); })[0] || flows[0];
      activeId = current.id;
      var listHtml = flows.map(function (f) {
        return '<button type="button" class="ai-session-item' + (String(f.id) === String(activeId) ? " active" : "") + '" data-id="' + esc(f.id) + '">' +
          "<strong>" + esc(f.name || f.flow_name || f.title || ("流程 #" + f.id)) + "</strong>" +
          '<span class="panel-note">' + esc(f.code || f.flow_key || f.id) + " · " + esc(f.status || "—") + "</span></button>";
      }).join("");
      var def = current.definition || current.graph || current.config || current.dsl || current.content || "";
      var nodes = [];
      var edges = [];
      try {
        var parsed = typeof def === "string" ? JSON.parse(def) : def;
        if (parsed && typeof parsed === "object") {
          nodes = parsed.nodes || parsed.steps || [];
          edges = parsed.edges || parsed.links || [];
        }
      } catch (e) {}
      var nodeHtml = nodes.length
        ? '<div class="flow-nodes">' + nodes.map(function (n, i) {
            return '<div class="flow-node"><div class="flow-node-id">' + esc(n.id || n.key || n.name || ("节点 " + (i + 1))) + '</div>' +
              '<div class="flow-node-type">' + esc(n.type || n.kind || "step") + "</div>" +
              '<div class="panel-note">' + esc(n.name || n.label || "") + "</div></div>";
          }).join("") + "</div>"
        : "";
      var edgeHtml = edges.length
        ? '<div class="panel-note">连线：' + edges.map(function (e) { return esc((e.from || e.source || "") + " → " + (e.to || e.target || "")); }).join("；") + "</div>"
        : "";
      body.innerHTML =
        '<div class="flow-side">' + listHtml + "</div>" +
        '<div class="flow-detail">' +
        '<div class="panel-head"><h2 class="panel-title">' + esc(current.name || current.flow_name || ("流程 #" + current.id)) + "</h2>" + flavorTag(current.status) + "</div>" +
        (nodeHtml || '<div class="banner banner--info">当前定义未包含 nodes/steps 结构，下面显示原始配置。</div>') +
        edgeHtml +
        '<pre class="log-detail-json">' + esc(pretty(def || current)) + "</pre>" +
        "</div>";
      Array.prototype.forEach.call(body.querySelectorAll(".ai-session-item"), function (btn) {
        btn.addEventListener("click", function () {
          activeId = btn.getAttribute("data-id");
          renderFlows();
        });
      });
    }

    function renderInstances() {
      if (!instances.length) {
        body.innerHTML = '<div class="empty">暂无运行实例。</div>';
        return;
      }
      body.innerHTML =
        '<div class="table-wrap flow-instance-table"><table><thead><tr><th>实例ID</th><th>流程</th><th>状态</th><th>开始时间</th><th>结束时间</th><th>输入/输出</th></tr></thead><tbody>' +
        instances.map(function (it) {
          return "<tr><td class=\"mono\">" + esc(it.id) + "</td><td>" + esc(it.flow_name || it.flow_id || "—") + "</td><td>" + flavorTag(it.status) + "</td>" +
            "<td>" + esc(fmtTime(it.create_time || it.started_at || it.start_time)) + "</td>" +
            "<td>" + esc(fmtTime(it.finish_time || it.ended_at || it.complete_time)) + "</td>" +
            '<td><button type="button" class="btn-link" data-inst="' + esc(it.id) + '">查看</button></td></tr>';
        }).join("") + "</tbody></table></div>";
      Array.prototype.forEach.call(body.querySelectorAll("[data-inst]"), function (btn) {
        btn.addEventListener("click", async function () {
          try {
            var res = await root.api("GET", "/api/v1/generic/ai_flow_instance/" + encodeURIComponent(btn.getAttribute("data-inst")));
            root.openModal({ title: "实例详情 #" + btn.getAttribute("data-inst"), size: "lg", body: '<pre class="log-detail-json">' + esc(pretty(res.data)) + "</pre>", footer: [{ label: "关闭", onClick: function (h) { h.close(); } }] });
          } catch (error) { root.toast("加载失败：" + error.message, "error"); }
        });
      });
    }

    function paint() {
      if (activeTab === "flows") renderFlows();
      else renderInstances();
    }
    container.querySelector("#tab-flows").addEventListener("click", function () { activeTab = "flows"; paint(); });
    container.querySelector("#tab-instances").addEventListener("click", function () { activeTab = "instances"; paint(); });
    container.querySelector("#flow-table").addEventListener("click", function () { root.navigate("/system/tables/ai_flow"); });
    container.querySelector("#flow-refresh").addEventListener("click", function () { root.rerender(); });
    paint();
  }

  // ==================== 工作流待办看板（覆盖 /workflow/task） ====================
  async function renderWorkflowBoard(container) {
    var tasks = [];
    var keyword = "";

    container.innerHTML =
      '<div class="page-head"><div><h1>流程任务</h1><p>按状态分泳道查看流程任务，支持认领、通过、驳回和关键字过滤。</p></div>' +
      '<div class="page-actions"><button type="button" class="btn" id="wf-refresh">刷新</button>' +
      '<button type="button" class="btn" id="wf-table">表格视图</button></div></div>' +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="wf-search" placeholder="搜索任务名 / 办理人 / 节点">' +
      '<button type="button" class="btn" id="wf-search-btn">搜索</button>' +
      '<button type="button" class="btn" id="wf-search-reset">重置</button>' +
      '</div><span class="panel-note" id="wf-total"></span></div>' +
      '<div class="wf-board" id="wf-board"></div></section>';

    var board = container.querySelector("#wf-board");
    var totalEl = container.querySelector("#wf-total");

    async function load() {
      var res = await root.api("GET", "/api/v1/generic/wf_bpmn_task?page=1&pageSize=200");
      tasks = (res.data && res.data.items) || [];
      paint();
    }

    function visible() {
      var kw = keyword.toLowerCase();
      if (!kw) return tasks;
      return tasks.filter(function (t) {
        return [t.task_name, t.assignee_name, t.node_id, t.instance_id, t.comment].some(function (v) {
          return String(v || "").toLowerCase().indexOf(kw) >= 0;
        });
      });
    }

    function statusClass(status) {
      var s = String(status || "").toUpperCase();
      if (s === "COMPLETED") return "tag--ok";
      if (s === "CANCELLED" || s === "REJECTED") return "tag--danger";
      if (s === "PENDING" || s === "CLAIMED") return "tag--warn";
      return "tag--muted";
    }

    function cardHtml(t) {
      var status = String(t.status || "UNKNOWN").toUpperCase();
      var actionable = status === "PENDING" || status === "CLAIMED";
      var actions = "";
      if (status === "PENDING") {
        actions += '<button type="button" class="btn btn--sm" data-wf-act="claim" data-id="' + esc(t.task_id) + '">认领</button>';
      }
      if (actionable) {
        actions += '<button type="button" class="btn btn--sm btn--primary" data-wf-act="approve" data-id="' + esc(t.task_id) + '">通过</button>';
        actions += '<button type="button" class="btn btn--sm btn--danger" data-wf-act="reject" data-id="' + esc(t.task_id) + '">驳回</button>';
      }
      return (
        '<article class="wf-card" data-task="' + esc(t.task_id) + '">' +
        '<div class="wf-card-head"><strong>' + esc(t.task_name || t.node_id || "未命名任务") + '</strong>' +
        '<span class="tag ' + statusClass(status) + '">' + esc(status) + "</span></div>" +
        '<div class="panel-note">实例 #' + esc(t.instance_id || "—") + " · 节点 " + esc(t.node_id || "—") + "</div>" +
        '<div class="panel-note">办理人：' + esc(t.assignee_name || "未分配") + (t.decision ? " · 决定：" + esc(t.decision) : "") + "</div>" +
        '<div class="panel-note">创建：' + esc(fmtTime(t.create_time)) + (t.complete_time ? " · 完成：" + esc(fmtTime(t.complete_time)) : "") + "</div>" +
        (t.comment ? '<div class="wf-comment">' + esc(t.comment) + "</div>" : "") +
        (actions ? '<div class="wf-actions">' + actions + "</div>" : "") +
        "</article>"
      );
    }

    function paint() {
      var items = visible();
      totalEl.textContent = "共 " + items.length + " / " + tasks.length + " 条任务";
      var laneOrder = ["PENDING", "CLAIMED", "COMPLETED", "CANCELLED"];
      var lanes = {};
      laneOrder.forEach(function (s) { lanes[s] = []; });
      items.forEach(function (t) {
        var s = String(t.status || "OTHER").toUpperCase();
        if (!lanes[s]) lanes[s] = [];
        lanes[s].push(t);
      });
      Object.keys(lanes).forEach(function (status) {
        if (!lanes[status].length && laneOrder.indexOf(status) < 0) delete lanes[status];
      });
      board.innerHTML = Object.keys(lanes).map(function (status) {
        var list = lanes[status];
        return '<div class="wf-lane"><div class="wf-lane-head"><strong>' + esc(status) + '</strong><span class="panel-note">' + list.length + "</span></div>" +
          (list.length ? list.map(cardHtml).join("") : '<div class="search-empty">暂无任务</div>') + "</div>";
      }).join("");

      Array.prototype.forEach.call(board.querySelectorAll("[data-wf-act]"), function (btn) {
        btn.addEventListener("click", async function () {
          var id = btn.getAttribute("data-id");
          var act = btn.getAttribute("data-wf-act");
          if (act === "claim") {
            btn.disabled = true;
            try {
              await root.api("POST", "/api/v1/workflow/task/claim", { taskId: id });
              root.toast("已认领任务", "success");
              await load();
            } catch (error) {
              root.toast("认领失败：" + error.message, "error");
              btn.disabled = false;
            }
            return;
          }
          root.openModal({
            title: (act === "approve" ? "通过任务" : "驳回任务") + " #" + id,
            size: "md",
            body: '<label class="field-row"><span class="field-label">办理意见</span><textarea class="textarea" id="wf-comment" placeholder="可选：填写审批意见"></textarea></label>',
            footer: [
              { label: "取消", onClick: function (h) { h.close(); } },
              {
                label: act === "approve" ? "确认通过" : "确认驳回",
                kind: act === "approve" ? "primary" : "danger",
                onClick: async function (h, okBtn) {
                  var comment = String(h.body.querySelector("#wf-comment").value || "").trim();
                  okBtn.disabled = true;
                  try {
                    await root.api("POST", "/api/v1/workflow/task/complete", {
                      taskId: id,
                      decision: act === "approve" ? "APPROVE" : "REJECT",
                      comment: comment,
                    });
                    root.toast(act === "approve" ? "任务已通过" : "任务已驳回", "success");
                    h.close();
                    await load();
                  } catch (error) {
                    okBtn.disabled = false;
                    root.toast("提交失败：" + error.message, "error");
                  }
                },
              },
            ],
          });
        });
      });
    }

    var searchInput = container.querySelector("#wf-search");
    var doSearch = function () { keyword = searchInput.value.trim(); paint(); };
    container.querySelector("#wf-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (e) { if (e.key === "Enter") doSearch(); });
    container.querySelector("#wf-search-reset").addEventListener("click", function () { searchInput.value = ""; keyword = ""; paint(); });
    container.querySelector("#wf-table").addEventListener("click", function () { root.navigate("/system/tables/wf_bpmn_task"); });
    container.querySelector("#wf-refresh").addEventListener("click", function () { load().catch(function (error) { root.toast("刷新失败：" + error.message, "error"); }); });
    await load();
  }

  // ==================== 报表中心（覆盖 /report/definition） ====================
  async function renderReportCenter(container) {
    var defs = [];
    var exports = [];
    var activeId = null;
    var activeTab = "defs";
    var lastRun = null;

    function b64ToBlob(b64, contentType) {
      var binary = atob(String(b64 || ""));
      var bytes = new Uint8Array(binary.length);
      for (var i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
      return new Blob([bytes], { type: contentType || "application/octet-stream" });
    }

    function saveBlob(blob, name) {
      var url = URL.createObjectURL(blob);
      var a = document.createElement("a");
      a.href = url;
      a.download = name || "report";
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
    }

    async function downloadJobFile(jobId, anchorBtn) {
      if (anchorBtn) anchorBtn.disabled = true;
      try {
        var res = await root.api("GET", "/api/v1/report/runtime/exports/" + encodeURIComponent(jobId) + "/file");
        var data = res.data || {};
        var file = data.file || {};
        saveBlob(b64ToBlob(data.contentBase64 || file.content_base64, file.content_type), file.file_name || ("report-" + jobId));
        root.toast("已下载 " + (file.file_name || "报表文件"), "success");
      } catch (error) {
        root.toast("下载失败：" + error.message, "error");
      } finally {
        if (anchorBtn) anchorBtn.disabled = false;
      }
    }

    async function exportRun(runId, fmt, anchorBtn) {
      if (anchorBtn) anchorBtn.disabled = true;
      try {
        var created = await root.api("POST", "/api/v1/report/runtime/runs/" + encodeURIComponent(runId) + "/exports", { format: fmt });
        var jobId = (created.data || {}).jobId;
        if (!jobId) throw new Error("未返回导出任务 ID");
        await downloadJobFile(jobId, null);
        await load();
      } catch (error) {
        root.toast("导出失败：" + error.message, "error");
      } finally {
        if (anchorBtn) anchorBtn.disabled = false;
      }
    }

    container.innerHTML =
      '<div class="page-head"><div><h1>报表中心</h1><p>查看报表定义、SQL/数据集草稿，提交运行任务并跟踪导出作业。</p></div>' +
      '<div class="page-actions"><button type="button" class="btn" id="rpt-refresh">刷新</button>' +
      '<button type="button" class="btn" id="rpt-table">表格视图</button></div></div>' +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<button type="button" class="btn btn--sm" id="rpt-tab-defs">报表定义</button>' +
      '<button type="button" class="btn btn--sm" id="rpt-tab-exports">导出任务</button>' +
      '</div><span class="panel-note" id="rpt-note"></span></div><div class="flow-shell" id="rpt-body"></div></section>';

    var body = container.querySelector("#rpt-body");
    var note = container.querySelector("#rpt-note");

    async function load() {
      var defRes = await root.api("GET", "/api/v1/report/definitions");
      defs = (defRes.data && defRes.data.items) || [];
      var expRes = await root.api("GET", "/api/v1/report/runtime/exports").catch(function () { return { data: { items: [] } }; });
      exports = (expRes.data && expRes.data.items) || [];
      if (!activeId && defs.length) activeId = defs[0].report_id || defs[0].id;
      paint();
    }

    function defStatus(status) {
      var s = String(status || "").toUpperCase();
      var cls = s === "PUBLISHED" ? "tag--ok" : s === "ARCHIVED" ? "tag--muted" : "tag--warn";
      return '<span class="tag ' + cls + '">' + esc(s || "DRAFT") + "</span>";
    }

    function paintDefs() {
      note.textContent = defs.length + " 个报表定义";
      if (!defs.length) {
        body.innerHTML = '<div class="empty">暂无报表定义，可切换到表格视图新增。</div>';
        return;
      }
      var current = defs.filter(function (d) { return String(d.report_id || d.id) === String(activeId); })[0] || defs[0];
      activeId = current.report_id || current.id;
      var listHtml = defs.map(function (d) {
        var id = d.report_id || d.id;
        return '<button type="button" class="ai-session-item' + (String(id) === String(activeId) ? " active" : "") + '" data-id="' + esc(id) + '">' +
          "<strong>" + esc(d.name || d.code || ("报表 #" + id)) + "</strong>" +
          '<span class="panel-note">' + esc(d.code || "") + " · " + esc(d.kind || "SQL") + " · " + esc(d.status || "DRAFT") + "</span></button>";
      }).join("");
      var sql = current.draft_json || current.sql_text || current.sql || current.dataset_json || "";
      body.innerHTML =
        '<div class="flow-side">' + listHtml + "</div>" +
        '<div class="flow-detail">' +
        '<div class="panel-head"><h2 class="panel-title">' + esc(current.name || current.code || "报表") + "</h2>" +
        '<div class="toolbar-group">' + defStatus(current.status) +
        '<button type="button" class="btn btn--sm btn--primary" id="rpt-run">运行报表</button></div></div>' +
        '<div class="kv-grid"><div><span class="panel-note">编码</span><strong>' + esc(current.code || "—") + "</strong></div>" +
        '<div><span class="panel-note">类型</span><strong>' + esc(current.kind || "—") + "</strong></div>" +
        '<div><span class="panel-note">版本</span><strong>' + esc(current.draft_revision || current.published_version_id || "—") + "</strong></div></div>" +
        (sql ? '<pre class="log-detail-json">' + esc(String(sql)) + "</pre>" : '<div class="empty">该定义暂无 SQL / 数据集草稿。</div>') +
        '<pre class="log-detail-json">' + esc(pretty(current)) + "</pre>" +
        '<div id="rpt-result"></div></div>';

      Array.prototype.forEach.call(body.querySelectorAll(".ai-session-item"), function (btn) {
        btn.addEventListener("click", function () { activeId = btn.getAttribute("data-id"); paintDefs(); });
      });
      var resultEl = body.querySelector("#rpt-result");
      if (resultEl && lastRun && String(lastRun.reportId) === String(activeId)) {
        var cols = Array.isArray(lastRun.columns) ? lastRun.columns : [];
        var rows = Array.isArray(lastRun.rows) ? lastRun.rows : [];
        var preview = rows.slice(0, 100);
        var tableHtml = '<div class="table-wrap"><table><thead><tr>' + cols.map(function (c) { return "<th>" + esc(c) + "</th>"; }).join("") + "</tr></thead><tbody>" +
          (preview.length ? preview.map(function (row) {
            return "<tr>" + cols.map(function (c) {
              var v = row ? row[c] : "";
              if (v !== null && typeof v === "object") v = JSON.stringify(v);
              return "<td>" + esc(v === null || v === undefined ? "" : String(v)) + "</td>";
            }).join("") + "</tr>";
          }).join("") : '<tr><td colspan="' + Math.max(1, cols.length) + '" class="empty">查询结果为空</td></tr>') +
          "</tbody></table></div>";
        resultEl.innerHTML =
          '<div class="panel-head"><h2 class="panel-title">运行结果 · #' + esc(lastRun.runId) + '</h2>' +
          '<div class="toolbar-group"><span class="tag tag--ok">' + esc(lastRun.state || "SUCCEEDED") + '</span>' +
          '<span class="panel-note">' + rows.length + ' 行' + (rows.length > 100 ? "（预览前 100 行）" : "") + '</span>' +
          '<button type="button" class="btn btn--sm" data-rpt-export="csv">导出 CSV</button>' +
          '<button type="button" class="btn btn--sm" data-rpt-export="html">导出 HTML</button>' +
          '<button type="button" class="btn btn--sm" data-rpt-export="xlsx">导出 XLSX</button></div></div>' +
          (cols.length ? tableHtml : '<div class="empty">该报表未返回列信息。</div>');
        Array.prototype.forEach.call(resultEl.querySelectorAll("[data-rpt-export]"), function (btn) {
          btn.addEventListener("click", function () { exportRun(lastRun.runId, btn.getAttribute("data-rpt-export"), btn); });
        });
      }
      body.querySelector("#rpt-run").addEventListener("click", function () {
        root.openModal({
          title: "运行报表 · " + (current.name || current.code),
          size: "md",
          body: '<label class="field-row"><span class="field-label">运行参数（JSON，可留空）</span><textarea class="textarea" id="rpt-params" placeholder=\'{"startDate":"2026-01-01"}\'></textarea></label>',
          footer: [
            { label: "取消", onClick: function (h) { h.close(); } },
            {
              label: "提交运行",
              kind: "primary",
              onClick: async function (h, okBtn) {
                var raw = String(h.body.querySelector("#rpt-params").value || "").trim();
                var params = {};
                if (raw) {
                  try { params = JSON.parse(raw); } catch (e) { root.toast("参数必须是合法 JSON", "error"); return; }
                }
                okBtn.disabled = true;
                try {
                  var res = await root.api("POST", "/api/v1/report/runtime/runs", { reportId: activeId, parameters: params });
                  var data = res.data || {};
                  lastRun = data;
                  root.toast("运行完成：" + (data.rowCount || 0) + " 行 / " + (data.state || "SUCCEEDED"), "success");
                  h.close();
                  await load();
                } catch (error) {
                  okBtn.disabled = false;
                  root.toast("提交失败：" + error.message, "error");
                }
              },
            },
          ],
        });
      });
    }

    function paintExports() {
      note.textContent = exports.length + " 个导出任务";
      if (!exports.length) {
        body.innerHTML = '<div class="empty">暂无导出任务。</div>';
        return;
      }
      body.innerHTML = '<div class="table-wrap flow-instance-table"><table><thead><tr><th>任务ID</th><th>报表</th><th>状态</th><th>格式</th><th>创建时间</th><th>文件</th></tr></thead><tbody>' +
        exports.map(function (e) {
          var jobId = e.job_id || e.id;
          return '<tr><td class="mono">' + esc(jobId) + '</td><td>' + esc(e.run_id || e.report_id || e.report_name || "—") + "</td><td>" +
            '<span class="tag tag--ok">' + esc(e.state || e.status || "—") + "</span></td><td>" + esc(e.format || "—") + "</td><td>" +
            esc(fmtTime(e.create_time)) + '</td><td><button type="button" class="btn-link" data-export="' + esc(jobId) + '">查看</button> ' +
            '<button type="button" class="btn-link" data-download="' + esc(jobId) + '">下载</button></td></tr>';
        }).join("") + "</tbody></table></div>";
      Array.prototype.forEach.call(body.querySelectorAll("[data-export]"), function (btn) {
        btn.addEventListener("click", async function () {
          try {
            var res = await root.api("GET", "/api/v1/report/runtime/exports/" + encodeURIComponent(btn.getAttribute("data-export")));
            root.openModal({ title: "导出任务 #" + btn.getAttribute("data-export"), size: "lg", body: '<pre class="log-detail-json">' + esc(pretty(res.data)) + "</pre>", footer: [{ label: "关闭", onClick: function (h) { h.close(); } }] });
          } catch (error) { root.toast("加载失败：" + error.message, "error"); }
        });
      });
      Array.prototype.forEach.call(body.querySelectorAll("[data-download]"), function (btn) {
        btn.addEventListener("click", function () { downloadJobFile(btn.getAttribute("data-download"), btn); });
      });
    }

    function paint() {
      if (activeTab === "defs") paintDefs();
      else paintExports();
    }

    container.querySelector("#rpt-tab-defs").addEventListener("click", function () { activeTab = "defs"; paint(); });
    container.querySelector("#rpt-tab-exports").addEventListener("click", function () { activeTab = "exports"; paint(); });
    container.querySelector("#rpt-table").addEventListener("click", function () { root.navigate("/system/tables/rpt_definition"); });
    container.querySelector("#rpt-refresh").addEventListener("click", function () { load().catch(function (error) { root.toast("刷新失败：" + error.message, "error"); }); });
    await load();
  }

  // ==================== SN 追溯时间线（覆盖 /production-execution/sn） ====================
  async function renderSnTrace(container) {
    var sns = [];
    var keyword = "";
    var activeSn = null;
    var snSource = "pro";
    var steps = [];
    var bindLogs = [];
    var allSns = [];

    container.innerHTML =
      '<div class="page-head"><div><h1>生产序列号追溯</h1><p>按 SN 查看工单 / 流转卡 / 工序进度 / 绑定关系时间线；无生产 SN 时自动展示仓储序列号。</p></div>' +
      '<div class="page-actions"><button type="button" class="btn" id="sn-table">表格视图</button></div></div>' +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="sn-search" placeholder="输入 SN 编码 / 工单号 / 物料编码">' +
      '<button type="button" class="btn" id="sn-search-btn">追溯</button>' +
      '<button type="button" class="btn" id="sn-reset">重置</button>' +
      '</div><span class="panel-note" id="sn-note"></span></div>' +
      '<div class="trace-shell" id="sn-body"></div></section>';

    var body = container.querySelector("#sn-body");
    var note = container.querySelector("#sn-note");

    async function load() {
      var q = keyword ? "&keyword=" + encodeURIComponent(keyword) : "";
      var res = await root.api("GET", "/api/v1/generic/pro_sn?page=1&pageSize=200" + q);
      sns = (res.data && res.data.items) || [];
      snSource = "pro";
      if (!sns.length) {
        var wmRes = await root.api("GET", "/api/v1/generic/wm_sn?page=1&pageSize=200" + q).catch(function () { return { data: { items: [] } }; });
        sns = ((wmRes.data && wmRes.data.items) || []).map(function (s) {
          return Object.assign({}, s, { sn_status: s.sn_status || s.status || "IN_STOCK", wo_no: s.wo_no || "—", card_no: s.card_no || "—" });
        });
        snSource = "wm";
      }
      if (sns.length && !activeSn) activeSn = sns[0].sn_code || String(sns[0].sn_id);
      await loadActive();
    }

    async function loadActive() {
      steps = [];
      bindLogs = [];
      var row = sns.filter(function (s) { return String(s.sn_code || s.sn_id) === String(activeSn); })[0];
      if (!row) {
        paint();
        return;
      }
      if (snSource === "wm") {
        steps = [];
        bindLogs = [];
        allSns = [];
        paint();
        return;
      }
      var calls = [
        root.api("GET", "/api/v1/generic/pro_flow_card_step?page=1&pageSize=200&keyword=" + encodeURIComponent(row.card_no || "")).catch(function () { return { data: { items: [] } }; }),
        root.api("GET", "/api/v1/generic/mes_sn_bind_log?page=1&pageSize=200&keyword=" + encodeURIComponent(row.sn_code || "")).catch(function () { return { data: { items: [] } }; }),
        root.api("GET", "/api/v1/generic/pro_sn?page=1&pageSize=200&keyword=" + encodeURIComponent(row.sn_code || "")).catch(function () { return { data: { items: [] } }; }),
      ];
      var results = await Promise.all(calls);
      steps = ((results[0].data && results[0].data.items) || []).filter(function (s) { return !row.card_id || String(s.card_id) === String(row.card_id); });
      bindLogs = ((results[1].data && results[1].data.items) || []).filter(function (b) {
        return String(b.parent_sn_code || b.component_sn_code || "").indexOf(row.sn_code || "") >= 0;
      });
      allSns = (results[2].data && results[2].data.items) || [];
      paint();
    }

    function paint() {
      note.textContent = sns.length + " 条匹配 SN";
      if (!sns.length) {
        body.innerHTML = '<div class="empty">未找到匹配的生产序列号。可点击“表格视图”新增或维护。</div>';
        return;
      }
      var row = sns.filter(function (s) { return String(s.sn_code || s.sn_id) === String(activeSn); })[0] || sns[0];
      activeSn = row.sn_code || String(row.sn_id);
      var listHtml = sns.slice(0, 80).map(function (s) {
        var key = s.sn_code || String(s.sn_id);
        return '<button type="button" class="ai-session-item' + (String(key) === String(activeSn) ? " active" : "") + '" data-sn="' + esc(key) + '">' +
          "<strong class=\"mono\">" + esc(key) + "</strong>" +
          '<span class="panel-note">' + esc(s.material_name || s.material_code || "—") + " · " + esc(s.sn_status || "—") + " · " + esc(s.wo_no || "—") + "</span></button>";
      }).join("");

      var events = [];
      events.push({ time: row.create_time, title: snSource === "wm" ? "仓储 SN 建档" : "SN 建档", desc: "状态 " + (row.sn_status || "—") + (snSource === "wm" ? "，仓库 " + (row.warehouse_name || row.warehouse_code || "—") + "，库位 " + (row.location_code || "—") + "，来源单 " + (row.source_doc_no || "—") : "，工单 " + (row.wo_no || "—") + "，流转卡 " + (row.card_no || "—")), tag: "tag--ok" });
      if (snSource === "wm" && row.update_time) {
        events.push({ time: row.update_time, title: "仓储 SN 最近更新", desc: "当前状态 " + (row.sn_status || "—") + "，批次 " + (row.batch_code || "—"), tag: "tag--muted" });
      }
      steps.forEach(function (s) {
        events.push({
          time: s.actual_start_time || s.create_time,
          title: "工序 " + (s.process_name || s.process_code || ("#" + s.sequence_num)),
          desc: "状态 " + (s.step_status || "—") + "，操作员 " + (s.operator_name || "—") + "，良品 " + (s.good_qty || 0) + " / 不良 " + (s.defect_qty || 0),
          tag: s.step_status === "COMPLETED" ? "tag--ok" : "tag--warn",
        });
        if (s.actual_end_time) {
          events.push({
            time: s.actual_end_time,
            title: "工序完成 · " + (s.process_name || s.process_code || ("#" + s.sequence_num)),
            desc: "结束时间已记录，良品 " + (s.good_qty || 0) + "，不良 " + (s.defect_qty || 0),
            tag: "tag--ok",
          });
        }
      });
      bindLogs.forEach(function (b) {
        events.push({
          time: b.create_time || b.update_time,
          title: "SN 绑定 · " + (b.action || "BIND"),
          desc: "父件 " + (b.parent_sn_code || "—") + " ← 子件 " + (b.component_sn_code || b.new_component_sn_code || "—") + (b.reason ? "；" + b.reason : ""),
          tag: "tag--muted",
        });
      });
      events = events.filter(function (e) { return e.time; }).sort(function (a, b) { return String(a.time).localeCompare(String(b.time)); });
      var childSn = allSns.filter(function (s) { return String(s.parent_sn_code || "") === String(row.sn_code || ""); });

      body.innerHTML =
        '<div class="flow-side">' + listHtml + "</div>" +
        '<div class="flow-detail">' +
        '<div class="panel-head"><h2 class="panel-title mono">' + esc(row.sn_code || ("SN #" + row.sn_id)) + "</h2>" +
        '<span class="tag ' + (row.sn_status === "SCRAPPED" ? "tag--danger" : "tag--ok") + '">' + esc(row.sn_status || "—") + "</span></div>" +
        '<div class="kv-grid">' +
        "<div><span class=\"panel-note\">物料</span><strong>" + esc((row.material_code || "—") + " " + (row.material_name || "")) + "</strong></div>" +
        (snSource === "wm"
          ? "<div><span class=\"panel-note\">仓库 / 库位</span><strong>" + esc((row.warehouse_name || row.warehouse_code || "—") + " / " + (row.location_code || "—")) + "</strong></div>" +
            "<div><span class=\"panel-note\">批次</span><strong>" + esc(row.batch_code || "—") + "</strong></div>" +
            "<div><span class=\"panel-note\">来源单据</span><strong>" + esc((row.source_doc_type || "—") + " " + (row.source_doc_no || "")) + "</strong></div>"
          : "<div><span class=\"panel-note\">工单 / 流转卡</span><strong>" + esc((row.wo_no || "—") + " / " + (row.card_no || "—")) + "</strong></div>" +
            "<div><span class=\"panel-note\">父级 SN</span><strong class=\"mono\">" + esc(row.parent_sn_code || "—") + "</strong></div>" +
            "<div><span class=\"panel-note\">子级 SN</span><strong>" + childSn.length + " 个</strong></div>" +
            "<div><span class=\"panel-note\">当前步序</span><strong>" + esc(row.current_step_seq || "—") + "</strong></div>") +
        "</div>" +
        '<h3 class="panel-title">追溯时间线</h3>' +
        (events.length ? '<ol class="trace-timeline">' + events.map(function (e) {
          return '<li><span class="trace-dot"></span><div><div class="trace-time">' + esc(fmtTime(e.time)) + ' <span class="tag ' + e.tag + '">' + esc(e.title) + "</span></div>" +
            '<div class="trace-desc">' + esc(e.desc) + "</div></div></li>";
        }).join("") + "</ol>" : '<div class="empty">暂无可展示的工序/绑定时间线数据。</div>') +
        (childSn.length ? '<h3 class="panel-title">下级 SN</h3><div class="flow-nodes">' + childSn.map(function (c) {
          return '<div class="flow-node"><div class="flow-node-id mono">' + esc(c.sn_code) + '</div><div class="panel-note">' + esc(c.material_name || c.material_code || "") + " · " + esc(c.sn_status || "") + "</div></div>";
        }).join("") + "</div>" : "") +
        "</div>";

      Array.prototype.forEach.call(body.querySelectorAll("[data-sn]"), function (btn) {
        btn.addEventListener("click", function () { activeSn = btn.getAttribute("data-sn"); loadActive(); });
      });
    }

    var input = container.querySelector("#sn-search");
    var doSearch = function () { keyword = input.value.trim(); activeSn = null; load().catch(function (error) { root.toast("查询失败：" + error.message, "error"); }); };
    container.querySelector("#sn-search-btn").addEventListener("click", doSearch);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") doSearch(); });
    container.querySelector("#sn-reset").addEventListener("click", function () { input.value = ""; keyword = ""; activeSn = null; load(); });
    container.querySelector("#sn-table").addEventListener("click", function () { root.navigate("/system/tables/" + (snSource === "wm" ? "wm_sn" : "pro_sn")); });
    await load();
  }

  root.registerPage("generic/pro_sn", renderSnTrace);
  root.registerPage("production-execution/sn", renderSnTrace);

  root.registerPage("generic/rpt_definition", renderReportCenter);
  root.registerPage("report/center", renderReportCenter);

  root.registerPage("generic/wf_bpmn_task", renderWorkflowBoard);
  root.registerPage("workflow/task", renderWorkflowBoard);

  // ==================== 系统信息总览（覆盖 /system/info） ====================
  async function renderSystemInfo(container) {
    async function totalOf(path) {
      try {
        var res = await root.api("GET", path);
        var data = res.data || {};
        if (typeof data.total === "number") return data.total;
        if (Array.isArray(data)) return data.length;
        if (data.items) return data.items.length;
        return 0;
      } catch (e) { return 0; }
    }

    var cacheRes = await root.api("GET", "/api/v1/monitor/cache").catch(function () { return { data: {} }; });
    var cache = cacheRes.data || {};
    var onlineRes = await root.api("GET", "/api/v1/monitor/online/list").catch(function () { return { data: {} }; });
    var online = onlineRes.data || {};
    var onlineCount = typeof online.total === "number" ? online.total : (online.items || []).length;
    var tablesRes = await root.api("GET", "/api/v1/meta/tables").catch(function () { return { data: [] }; });
    var tables = Array.isArray(tablesRes.data) ? tablesRes.data : [];
    var routersRes = await root.api("GET", "/getRouters").catch(function () { return { data: [] }; });
    var routers = Array.isArray(routersRes.data) ? routersRes.data : [];
    var pages = 0;
    routers.forEach(function (top) { pages += (top.children || []).length; });
    var counts = await Promise.all([
      totalOf("/api/v1/generic/sys_menu?page=1&pageSize=1"),
      totalOf("/api/v1/generic/sys_user?page=1&pageSize=1"),
      totalOf("/api/v1/generic/sys_oper_log?page=1&pageSize=1"),
      totalOf("/api/v1/generic/sys_logininfor?page=1&pageSize=1"),
    ]);

    var info = cache.info || {};
    var facts = [
      { label: "后端服务", value: "运行正常", hint: "HTTP 200 · PostgreSQL + Redis", tone: "ok" },
      { label: "Redis 键数量", value: info.keys || cache.dbSize || 0, hint: "缓存键（含会话与字典缓存）", tone: "ok" },
      { label: "在线用户", value: onlineCount, hint: "当前有效登录会话", tone: onlineCount > 0 ? "ok" : "warn" },
      { label: "数据表", value: tables.length, hint: "业务表已接入通用 CRUD 页面", tone: "ok" },
      { label: "菜单 / 按钮", value: counts[0], hint: "sys_menu 记录总数", tone: "ok" },
      { label: "可访问页面", value: pages, hint: "当前用户 getRouters 页面数", tone: "ok" },
      { label: "用户数", value: counts[1], hint: "sys_user 记录总数", tone: "ok" },
      { label: "操作日志", value: counts[2], hint: "sys_oper_log 审计记录", tone: "ok" },
      { label: "登录日志", value: counts[3], hint: "sys_logininfor 记录总数", tone: "ok" },
    ];
    var now = new Date();
    var timeText = now.getFullYear() + "-" + String(now.getMonth() + 1).padStart(2, "0") + "-" + String(now.getDate()).padStart(2, "0") + " " +
      String(now.getHours()).padStart(2, "0") + ":" + String(now.getMinutes()).padStart(2, "0") + ":" + String(now.getSeconds()).padStart(2, "0");

    container.innerHTML =
      '<div class="page-head"><div><h1>系统信息</h1><p>运行状态、缓存、在线用户与数据规模总览；检查时间 ' + esc(timeText) + '。</p></div>' +
      '<div class="page-actions"><button type="button" class="btn" id="info-refresh">刷新</button>' +
      '<button type="button" class="btn" id="info-cache">缓存管理</button>' +
      '<button type="button" class="btn" id="info-users">用户管理</button></div></div>' +
      '<div class="stats">' + facts.map(function (f) {
        return '<div class="stat' + (f.tone === "ok" ? " stat--ok" : "") + '"><div class="stat-label">' + esc(f.label) + '</div><div class="stat-value">' + esc(String(f.value)) + '</div>' +
          '<div class="stat-foot">' + esc(f.hint) + "</div></div>";
      }).join("") + "</div>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">常用入口</h2><span class="panel-note">快速跳转到审计与系统配置</span></div>' +
      '<div class="toolbar"><div class="toolbar-group">' +
      '<button type="button" class="btn btn--sm" data-go="/system/logs">操作日志</button>' +
      '<button type="button" class="btn btn--sm" data-go="/system/online-users">在线用户</button>' +
      '<button type="button" class="btn btn--sm" data-go="/system/cache">缓存监控</button>' +
      '<button type="button" class="btn btn--sm" data-go="/system/tables">数据表管理</button>' +
      '<button type="button" class="btn btn--sm" data-go="/system/menus">菜单管理</button>' +
      "</div></div></section>";

    container.querySelector("#info-refresh").addEventListener("click", function () { root.rerender(); });
    container.querySelector("#info-cache").addEventListener("click", function () { root.navigate("/system/cache"); });
    container.querySelector("#info-users").addEventListener("click", function () { root.navigate("/system/users"); });
    Array.prototype.forEach.call(container.querySelectorAll("[data-go]"), function (btn) {
      btn.addEventListener("click", function () { root.navigate(btn.getAttribute("data-go")); });
    });
  }

  root.registerPage("system/index", renderSystemInfo);
  root.registerPage("system/info", renderSystemInfo);

  root.registerPage("generic/ai_flow", renderAiFlow);
  root.registerPage("ai/flow", renderAiFlow);
})(window.hede_ERP);