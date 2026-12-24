/* hede_ERP AI 专用页面：智能对话（覆盖 /ai/session 通用表页面） */
(function (root) {
  "use strict";
  var esc = root.escapeHtml;

  function fmtTime(value) {
    if (!value) return "";
    var text = String(value);
    return text.length > 16 ? text.slice(0, 16).replace("T", " ") : text;
  }

  async function renderAssistant(container) {
    var body = await root.api("GET", "/api/v1/ai/chat/capabilities").catch(function () { return { data: {} }; });
    var caps = (body && body.data) || {};
    var sessionsRes = await root.api("GET", "/api/v1/ai/chat/sessions?page=1&pageSize=100");
    var sessions = (sessionsRes.data && sessionsRes.data.items) || [];
    var activeId = sessions.length ? sessions[0].id : null;
    var messages = [];

    container.innerHTML =
      '<div class="page-head"><div><h1>AI 智能对话</h1><p>支持多会话管理、上下文历史、反馈与模型状态展示；当前模型：' +
      esc((caps.models && caps.models[0] && (caps.models[0].modelName || caps.models[0].name)) || "默认模型 / local-rule") +
      '</p></div><div class="page-actions">' +
      '<button type="button" class="btn" id="ai-refresh">刷新</button>' +
      '<button type="button" class="btn btn--primary" id="ai-new-session">新建会话</button></div></div>' +
      '<section class="ai-shell">' +
      '<aside class="ai-sessions panel">' +
      '<div class="panel-head"><h2 class="panel-title">会话列表</h2><span class="panel-note">' + sessions.length + '</span></div>' +
      '<div class="ai-session-list" id="ai-session-list"></div>' +
      "</aside>" +
      '<section class="ai-chat panel">' +
      '<div class="ai-chat-head" id="ai-chat-title"></div>' +
      '<div class="ai-messages" id="ai-messages"></div>' +
      '<div class="ai-composer">' +
      '<textarea class="textarea" id="ai-input" rows="2" placeholder="输入消息，Ctrl+Enter 发送" maxlength="8000"></textarea>' +
      '<button type="button" class="btn btn--primary" id="ai-send">发送</button>' +
      "</div></section></section>";

    var listEl = container.querySelector("#ai-session-list");
    var msgEl = container.querySelector("#ai-messages");
    var titleEl = container.querySelector("#ai-chat-title");
    var inputEl = container.querySelector("#ai-input");
    var sendBtn = container.querySelector("#ai-send");

    function renderSessions() {
      if (!sessions.length) {
        listEl.innerHTML = '<div class="search-empty">暂无会话，点击“新建会话”开始。</div>';
        return;
      }
      listEl.innerHTML = sessions.map(function (s) {
        var active = String(s.id) === String(activeId) ? " active" : "";
        return (
          '<button type="button" class="ai-session-item' + active + '" data-id="' + esc(s.id) + '">' +
          '<strong>' + esc(s.title || "未命名会话") + "</strong>" +
          '<span class="panel-note">' + esc(s.modelName || "default") + " · " + esc(s.messageCount || 0) + " 条 · " + esc(fmtTime(s.updateTime || s.createTime)) + "</span>" +
          "</button>"
        );
      }).join("");
      Array.prototype.forEach.call(listEl.querySelectorAll(".ai-session-item"), function (btn) {
        btn.addEventListener("click", function () {
          activeId = btn.getAttribute("data-id");
          loadHistory();
        });
      });
    }

    function renderMessages() {
      var active = sessions.filter(function (s) { return String(s.id) === String(activeId); })[0];
      titleEl.innerHTML = active
        ? "<strong>" + esc(active.title || "未命名会话") + '</strong><span class="panel-note">' + esc(active.modelName || "") + "</span>"
        : "<strong>新会话</strong>";
      if (!active && !messages.length) {
        msgEl.innerHTML = '<div class="ai-empty">开始一段新对话，输入问题后发送。</div>';
        return;
      }
      if (!messages.length) {
        msgEl.innerHTML = '<div class="ai-empty">该会话暂无消息。</div>';
        return;
      }
      msgEl.innerHTML = messages.map(function (m) {
        var role = m.role === "user" ? "user" : "assistant";
        var label = role === "user" ? "我" : "AI";
        return (
          '<div class="ai-msg ai-msg--' + role + '">' +
          '<div class="ai-msg-meta">' + label + " · " + esc(fmtTime(m.createTime)) +
          (m.tokenUsage ? " · " + esc(m.tokenUsage) + " tokens" : "") + "</div>" +
          '<div class="ai-bubble">' + esc(m.content || "") + "</div></div>"
        );
      }).join("");
      msgEl.scrollTop = msgEl.scrollHeight;
    }

    async function loadSessions() {
      var res = await root.api("GET", "/api/v1/ai/chat/sessions?page=1&pageSize=100");
      sessions = (res.data && res.data.items) || [];
      renderSessions();
      renderMessages();
    }

    async function loadHistory() {
      renderSessions();
      if (!activeId) {
        messages = [];
        renderMessages();
        return;
      }
      try {
        var res = await root.api("GET", "/api/v1/ai/chat/history/" + encodeURIComponent(activeId));
        messages = (res.data && res.data.items) || [];
        renderMessages();
      } catch (error) {
        root.toast("加载会话失败：" + error.message, "error");
      }
    }

    async function send() {
      var content = inputEl.value.trim();
      if (!content) return;
      sendBtn.disabled = true;
      try {
        var payload = { content: content };
        if (activeId) payload.sessionId = activeId;
        var res = await root.api("POST", "/api/v1/ai/chat/send", payload);
        var data = res.data || {};
        if (data.sessionId) activeId = data.sessionId;
        inputEl.value = "";
        await loadSessions();
        await loadHistory();
      } catch (error) {
        root.toast("发送失败：" + error.message, "error");
      } finally {
        sendBtn.disabled = false;
      }
    }

    container.querySelector("#ai-new-session").addEventListener("click", function () {
      activeId = null;
      messages = [];
      renderSessions();
      renderMessages();
      inputEl.focus();
    });
    container.querySelector("#ai-refresh").addEventListener("click", function () {
      loadSessions().then(loadHistory).catch(function (error) {
        root.toast("刷新失败：" + error.message, "error");
      });
    });
    sendBtn.addEventListener("click", send);
    inputEl.addEventListener("keydown", function (event) {
      if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
        event.preventDefault();
        send();
      }
    });

    renderSessions();
    await loadHistory();
  }

  root.registerPage("generic/ai_session", renderAssistant);
  root.registerPage("ai/assistant", renderAssistant);
})(window.hede_ERP);