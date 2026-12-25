/* hede_ERP AI 专用页面：智能对话（覆盖 /ai/session 通用表页面） */
(function (root) {
  "use strict";
  var esc = root.escapeHtml;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };

  var LOC = ["zh", "en", "pt", "fr", "ur", "bn"];
  var AI_TEXTS = {
    aiTitle: ["AI 智能对话", "AI Assistant", "Assistente de IA", "Assistant IA", "AI معاون", "AI সহায়ক"],
    aiDesc: [
      "支持多会话管理、上下文历史、反馈与模型状态展示；当前模型：",
      "Conversations, history, feedback and model status; current model: ",
      "Conversas, histórico, feedback e status do modelo; modelo atual: ",
      "Conversations, historique, retours et état du modèle ; modèle actuel : ",
      "گفتگو، تاریخچہ، فیڈبیک اور ماڈل کی حالت؛ موجودہ ماڈل: ",
      "কথোপকথন, ইতিহাস, মতামত ও মডেল অবস্থা; বর্তমান মডেল: ",
    ],
    aiDefaultModel: ["默认模型 / local-rule", "Default model / local-rule", "Modelo padrão / local-rule", "Modèle par défaut / local-rule", "ڈیفالٹ ماڈل / local-rule", "ডিফল্ট মডেল / local-rule"],
    aiRefresh: ["刷新", "Refresh", "Atualizar", "Actualiser", "تازہ کریں", "রিফ্রেশ"],
    aiNewSession: ["新建会话", "New Conversation", "Nova Conversa", "Nouvelle conversation", "نئی گفتگو", "নতুন কথোপকথন"],
    aiSessions: ["会话列表", "Conversations", "Conversas", "Conversations", "گفتگو کی فہرست", "কথোপকথনের তালিকা"],
    aiInputPlaceholder: ["输入消息，Ctrl+Enter 发送", "Type a message, Ctrl+Enter to send", "Digite uma mensagem, Ctrl+Enter para enviar", "Saisissez un message, Ctrl+Entrée pour envoyer", "پیغام لکھیں، بھیجنے کے لیے Ctrl+Enter", "বার্তা লিখুন, Ctrl+Enter দিয়ে পাঠান"],
    aiSend: ["发送", "Send", "Enviar", "Envoyer", "بھیجیں", "পাঠান"],
    aiNoSessions: ["暂无会话，点击“新建会话”开始。", "No conversations yet. Click New Conversation to start.", "Nenhuma conversa ainda. Clique em Nova Conversa para começar.", "Aucune conversation. Cliquez sur Nouvelle conversation pour commencer.", "ابھی کوئی گفتگو نہیں۔ شروع کرنے کے لیے نئی گفتگو دبائیں۔", "এখনো কোনো কথোপকথন নেই। শুরু করতে নতুন কথোপকথনে ক্লিক করুন।"],
    aiUntitled: ["未命名会话", "Untitled Conversation", "Conversa sem título", "Conversation sans titre", "بے عنوان گفتگو", "শিরোনামহীন কথোপকথন"],
    aiMsgCount: ["{n} 条", "{n} messages", "{n} mensagens", "{n} messages", "{n} پیغامات", "{n}টি বার্তা"],
    aiNewChat: ["新会话", "New Conversation", "Nova Conversa", "Nouvelle conversation", "نئی گفتگو", "নতুন কথোপকথন"],
    aiStartHint: ["开始一段新对话，输入问题后发送。", "Start a new conversation by typing a question and sending it.", "Inicie uma nova conversa digitando uma pergunta e enviando.", "Démarrez une nouvelle conversation en saisissant une question puis en l'envoyant.", "نیا سوال لکھ کر گفتگو شروع کریں۔", "প্রশ্ন লিখে নতুন কথোপকথন শুরু করুন।"],
    aiEmptyMsgs: ["该会话暂无消息。", "This conversation has no messages yet.", "Esta conversa ainda não tem mensagens.", "Cette conversation n'a aucun message.", "اس گفتگو میں ابھی کوئی پیغام نہیں۔", "এই কথোপকথনে এখনো কোনো বার্তা নেই।"],
    aiMe: ["我", "Me", "Eu", "Moi", "میں", "আমি"],
    aiLoadFailed: ["加载会话失败：", "Failed to load conversation: ", "Falha ao carregar conversa: ", "Échec du chargement de la conversation : ", "گفتگو لوڈ نہیں ہوئی: ", "কথোপকথন লোড ব্যর্থ: "],
    aiSendFailed: ["发送失败：", "Failed to send: ", "Falha ao enviar: ", "Échec de l'envoi : ", "بھیجنے میں ناکامی: ", "পাঠাতে ব্যর্থ: "],
    aiRefreshFailed: ["刷新失败：", "Refresh failed: ", "Falha ao atualizar: ", "Échec de l'actualisation : ", "تازہ کرنے میں ناکامی: ", "রিফ্রেশ ব্যর্থ: "],
  };
  if (i18n && i18n.extend) {
    var dict = {};
    LOC.forEach(function (code) { dict[code] = {}; });
    Object.keys(AI_TEXTS).forEach(function (key) {
      LOC.forEach(function (code, idx) { dict[code][key] = AI_TEXTS[key][idx]; });
    });
    i18n.extend(dict);
  }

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
      '<div class="page-head"><div><h1>' + esc(t("aiTitle")) + "</h1><p>" + esc(t("aiDesc")) +
      esc((caps.models && caps.models[0] && (caps.models[0].modelName || caps.models[0].name)) || t("aiDefaultModel")) +
      '</p></div><div class="page-actions">' +
      '<button type="button" class="btn" id="ai-refresh">' + esc(t("aiRefresh")) + "</button>" +
      '<button type="button" class="btn btn--primary" id="ai-new-session">' + esc(t("aiNewSession")) + "</button></div></div>" +
      '<section class="ai-shell">' +
      '<aside class="ai-sessions panel">' +
      '<div class="panel-head"><h2 class="panel-title">' + esc(t("aiSessions")) + '</h2><span class="panel-note">' + sessions.length + '</span></div>' +
      '<div class="ai-session-list" id="ai-session-list"></div>' +
      "</aside>" +
      '<section class="ai-chat panel">' +
      '<div class="ai-chat-head" id="ai-chat-title"></div>' +
      '<div class="ai-messages" id="ai-messages"></div>' +
      '<div class="ai-composer">' +
      '<textarea class="textarea" id="ai-input" rows="2" placeholder="' + esc(t("aiInputPlaceholder")) + '" maxlength="8000"></textarea>' +
      '<button type="button" class="btn btn--primary" id="ai-send">' + esc(t("aiSend")) + "</button>" +
      "</div></section></section>";

    var listEl = container.querySelector("#ai-session-list");
    var msgEl = container.querySelector("#ai-messages");
    var titleEl = container.querySelector("#ai-chat-title");
    var inputEl = container.querySelector("#ai-input");
    var sendBtn = container.querySelector("#ai-send");

    function renderSessions() {
      if (!sessions.length) {
        listEl.innerHTML = '<div class="search-empty">' + esc(t("aiNoSessions")) + "</div>";
        return;
      }
      listEl.innerHTML = sessions.map(function (s) {
        var active = String(s.id) === String(activeId) ? " active" : "";
        return (
          '<button type="button" class="ai-session-item' + active + '" data-id="' + esc(s.id) + '">' +
          '<strong>' + esc(s.title || t("aiUntitled")) + "</strong>" +
          '<span class="panel-note">' + esc(s.modelName || "default") + " · " + esc(t("aiMsgCount", { n: s.messageCount || 0 })) + " · " + esc(fmtTime(s.updateTime || s.createTime)) + "</span>" +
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
        ? "<strong>" + esc(active.title || t("aiUntitled")) + '</strong><span class="panel-note">' + esc(active.modelName || "") + "</span>"
        : "<strong>" + esc(t("aiNewChat")) + "</strong>";
      if (!active && !messages.length) {
        msgEl.innerHTML = '<div class="ai-empty">' + esc(t("aiStartHint")) + "</div>";
        return;
      }
      if (!messages.length) {
        msgEl.innerHTML = '<div class="ai-empty">' + esc(t("aiEmptyMsgs")) + "</div>";
        return;
      }
      msgEl.innerHTML = messages.map(function (m) {
        var role = m.role === "user" ? "user" : "assistant";
        var label = role === "user" ? t("aiMe") : "AI";
        return (
          '<div class="ai-msg ai-msg--' + role + '">' +
          '<div class="ai-msg-meta">' + esc(label) + " · " + esc(fmtTime(m.createTime)) +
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
        root.toast(t("aiLoadFailed") + error.message, "error");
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
        root.toast(t("aiSendFailed") + error.message, "error");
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
        root.toast(t("aiRefreshFailed") + error.message, "error");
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