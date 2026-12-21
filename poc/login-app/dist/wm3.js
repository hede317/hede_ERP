(function () {
  "use strict";

  // Day 18 / Batch B-3：erp/wm 第三批页面（收货入库 / PDA 作业台）
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var can = function (perm) { return root.can ? root.can(perm) : true; };

  var WM3_TEXTS = {
    wm3ReceiveTitle: ["收货入库", "Material Receiving", "Recebimento de Material", "Réception de matériaux", "مٹیریل وصولی", "উপাদান গ্রহণ"],
    wm3ReceiveDesc: ["创建收货单（草稿 → 提交 → 上架确认 → 执行入库），支持序列号明细、采购回写与到货通知进度联动。", "Create receipts (draft -> submit -> shelf -> execute) with serial details, purchase writeback and arrival-notice progress.", "Crie recebimentos (rascunho -> enviar -> armazenar -> executar) com séries, writeback e progresso de aviso.", "Créez des réceptions (brouillon -> soumettre -> rangement -> exécution) avec séries, écriture d'achat et avis d'arrivée.", "وصولی دستاویز بنائیں (مسودہ → جمع → شیلف → اجراء)، سیریل تفصیل، خریداری رائٹ بیک اور اطلاعیہ پیش رفت کے ساتھ۔", "গ্রহণ দাখিল তৈরি করুন (খসড়া → জমা → শেল্ফ → সম্পাদন), সিরিয়াল বিবরণ, ক্রয় রাইটব্যাক ও আগমন বিজ্ঞপ্তিসহ।"],
    wm3PdaTitle: ["PDA 作业台", "PDA Workbench", "Bancada PDA", "Poste PDA", "PDA ورک بینچ", "PDA ওয়ার্কবেঞ্চ"],
    wm3PdaDesc: ["移动端作业入口：待办汇总、基础数据同步、PDA 收货与盘点待办列表。", "Mobile workbench: todo summary, basedata sync, PDA receiving and stocktaking todo lists.", "Bancada móvel: resumo de pendências, sincronização e listas de recebimento e inventário PDA.", "Poste mobile : résumé des tâches, synchronisation et listes PDA réception/inventaire.", "موبائل ورک بینچ: تودو خلاصہ، بنیادی ڈیٹا سنک اور PDA وصولی/گنتی فہرستیں۔", "মোবাইল ওয়ার্কবেঞ্চ: টুডু সারাংশ, বেসডাটা সিঙ্ক এবং PDA গ্রহণ/গণনা তালিকা।"],
    wm3NewReceive: ["新增收货单", "New receipt", "Novo recebimento", "Nouvelle réception", "نئی وصولی", "নতুন গ্রহণ"],
    wm3EditReceive: ["编辑收货单", "Edit receipt", "Editar recebimento", "Modifier la réception", "وصولی میں ترمیم", "গ্রহণ সম্পাদনা"],
    wm3DetailReceive: ["收货明细", "Receipt detail", "Detalhe do recebimento", "Détail de la réception", "وصولی تفصیل", "গ্রহণ বিবরণ"],
    wm3SubmitReceive: ["提交审批", "Submit", "Enviar", "Soumettre", "جمع کرائیں", "জমা"],
    wm3ShelfReceive: ["上架确认", "Confirm shelf", "Confirmar armazenamento", "Confirmer rangement", "شیلف تصدیق", "শেল্ফ নিশ্চিত"],
    wm3ExecuteReceive: ["执行入库", "Execute receipt", "Executar recebimento", "Exécuter réception", "وصولی لاگو کریں", "গ্রহণ সম্পাদন"],
    wm3ShelfLocation: ["上架库位", "Shelf location", "Local de armazenamento", "Emplacement de rangement", "شیلف لوکیشن", "শেল্ফ লোকেশন"],
    wm3ProcId: ["流程实例", "Process instance", "Instância do processo", "Instance de processus", "عمل کا نمونہ", "প্রক্রিয়া ইনস্ট্যান্স"],
    wm3Writeback: ["采购回写", "Purchase writeback", "Writeback de compra", "Écriture d'achat", "خریداری رائٹ بیک", "ক্রয় রাইটব্যাক"],
    wm3SyncBase: ["同步基础数据", "Sync basedata", "Sincronizar dados", "Synchroniser données", "بنیادی ڈیٹا سنک کریں", "বেসডাটা সিঙ্ক করুন"],
    wm3TodoSummary: ["待办汇总", "Todo summary", "Resumo de pendências", "Résumé des tâches", "تودو خلاصہ", "টুডু সারাংশ"],
    wm3ReceiveTodo: ["PDA 收货待办", "PDA receiving todo", "Pendências de recebimento PDA", "Tâches de réception PDA", "PDA وصولی تودو", "PDA গ্রহণ টুডু"],
    wm3StocktakingTodo: ["PDA 盘点待办", "PDA stocktaking todo", "Pendências de inventário PDA", "Tâches d'inventaire PDA", "PDA گنتی تودو", "PDA গণনা টুডু"],
    wm3BaseInfo: ["基础数据", "Basedata", "Dados básicos", "Données de base", "بنیادی ڈیٹا", "বেসডাটা"],
    wm3MaterialCount: ["物料数", "Materials", "Materiais", "Matériaux", "مٹیریل", "উপাদান"],
    wm3WarehouseCount: ["仓库数", "Warehouses", "Armazéns", "Entrepôts", "گودام", "গুদাম"],
    wm3LocationCount: ["库位数", "Locations", "Locais", "Emplacements", "لوکیشنز", "লোকেশন"],
    wm3LastSync: ["最近同步", "Last sync", "Última sincronização", "Dernière synchro", "آخری سنک", "সর্বশেষ সিঙ্ক"],
    wm3SelectFlow: ["审批流程ID", "Approval flow ID", "ID do fluxo", "ID du flux", "منظوری فلو آئی ڈی", "অনুমোদন ফ্লো আইডি"],
    wm3AddLine: ["添加行", "Add line", "Adicionar linha", "Ajouter ligne", "قطار شامل کریں", "সারি যোগ"],
    wm3QtyReceived: ["收货数量", "Received qty", "Qtd. recebida", "Qté reçue", "وصول مقدار", "গৃহীত পরিমাণ"],
    wm3ReceiveName: ["收货单名称", "Receipt name", "Nome do recebimento", "Nom de la réception", "وصولی کا نام", "গ্রহণের নাম"],
    wm3Vendor: ["供应商", "Vendor", "Fornecedor", "Fournisseur", "سپلائر", "সরবরাহকারী"],
    wm3PurCode: ["采购单号", "PO No.", "Nº do pedido", "N° de commande", "خریداری نمبر", "ক্রয় আদেশ নম্বর"],
    wm3ReceiveDate: ["收货日期", "Receive date", "Data de recebimento", "Date de réception", "وصولی تاریخ", "গ্রহণের তারিখ"],
    wm3SnCode: ["序列号", "Serial number", "Número de série", "N° de série", "سیریل نمبر", "সিরিয়াল নম্বর"],
    wm3NoReceiveTodo: ["暂无待收货/待上架收货单", "No pending PDA receipts", "Sem recebimentos PDA pendentes", "Aucune réception PDA en attente", "کوئی زیر التوا PDA وصولی نہیں", "কোনো অপেক্ষমাণ PDA গ্রহণ নেই"],
    wm3NoStocktakingTodo: ["暂无 PDA 盘点任务", "No PDA stocktaking tasks", "Sem tarefas de inventário PDA", "Aucune tâche d'inventaire PDA", "کوئی PDA گنتی کام نہیں", "কোনো PDA গণনা কাজ নেই"],
    wm3Synced: ["已同步基础数据：物料 {m} / 仓库 {w} / 库位 {l}", "Basedata synced: materials {m} / warehouses {w} / locations {l}", "Dados sincronizados: materiais {m} / armazéns {w} / locais {l}", "Données synchronisées : matériaux {m} / entrepôts {w} / emplacements {l}", "بنیادی ڈیٹا سنک: مٹیریل {m} / گودام {w} / لوکیشن {l}", "বেসডাটা সিঙ্ক: উপাদান {m} / গুদাম {w} / লোকেশন {l}"],
    wm3ShelfDone: ["上架确认完成，可执行入库", "Shelf confirmed; ready to execute", "Armazenamento confirmado", "Rangement confirmé", "شیلف تصدیق مکمل، اب لاگو کریں", "শেল্ফ নিশ্চিত, এখন সম্পাদন করুন"],
    wm3ExecuteDone: ["入库过账完成", "Receipt posted", "Recebimento lançado", "Réception validée", "وصولی پوسٹ ہو گئی", "গ্রহণ পোস্ট হয়েছে"],
    wm3PlanDetail: ["计划明细", "Plan detail", "Detalhe do plano", "Détail du plan", "منصوبہ تفصیل", "পরিকল্পনা বিবরণ"]
  };
  (function () {
    var codes = ["zh", "en", "pt", "fr", "ur", "bn"];
    var dict = { zh: {}, en: {}, pt: {}, fr: {}, ur: {}, bn: {} };
    Object.keys(WM3_TEXTS).forEach(function (key) { codes.forEach(function (code, idx) { dict[code][key] = WM3_TEXTS[key][idx]; }); });
    if (i18n.extend) i18n.extend(dict);
  })();

  var optionsCache = null;
  async function fetchOptions(force) {
    if (optionsCache && !force) return optionsCache;
    var body = await api("GET", "/api/v1/erp/common/options");
    optionsCache = body.data || {};
    return optionsCache;
  }
  function pageHead(title, desc, actionsHtml) {
    return '<div class="page-head"><div><h1>' + esc(title) + "</h1><p>" + esc(desc) + "</p></div>" +
      (actionsHtml ? '<div class="page-head-actions">' + actionsHtml + "</div>" : "") + "</div>";
  }
  function fieldHtml(labelText, controlHtml, opts) {
    opts = opts || {};
    return '<label class="field-row' + (opts.full ? " field-row--full" : "") + '"><span class="field-label">' + esc(labelText) +
      (opts.required ? '<span class="req">*</span>' : "") + "</span>" + controlHtml + "</label>";
  }
  function optionsHtml(list, selected) {
    var sel = selected === null || selected === undefined ? "" : String(selected);
    return (list || []).map(function (o) {
      return '<option value="' + esc(String(o.value)) + '"' + (String(o.value) === sel ? " selected" : "") + ">" + esc(o.label) + "</option>";
    }).join("");
  }
  function selectHtml(id, list, selected) { return '<select class="select" id="' + esc(id) + '">' + optionsHtml(list, selected) + "</select>"; }
  function pagerHtml(prefix, page, pages, total) {
    return '<div class="pager"><span>' + esc(t("totalRecords", { n: total })) + '</span><div class="pager-group">' +
      '<button type="button" class="btn btn--sm" id="' + prefix + '-prev"' + (page <= 1 ? " disabled" : "") + ">" + esc(t("prev")) + "</button>" +
      "<span>" + esc(t("pageInfo", { page: page, pages: pages })) + "</span>" +
      '<button type="button" class="btn btn--sm" id="' + prefix + '-next"' + (page >= pages ? " disabled" : "") + ">" + esc(t("next")) + "</button></div></div>";
  }
  function bindPager(container, prefix, state, pages, reload) {
    var prev = container.querySelector("#" + prefix + "-prev");
    var next = container.querySelector("#" + prefix + "-next");
    if (prev) prev.addEventListener("click", function () { if (state.page > 1) { state.page -= 1; reload(); } });
    if (next) next.addEventListener("click", function () { if (state.page < pages) { state.page += 1; reload(); } });
  }
  function bindSearch(container, prefix, state, reload, extra) {
    var input = container.querySelector("#" + prefix + "-search");
    var go = function () { state.keyword = input ? input.value.trim() : ""; state.page = 1; reload(); };
    var btn = container.querySelector("#" + prefix + "-search-btn");
    if (btn) btn.addEventListener("click", go);
    if (input) input.addEventListener("keydown", function (e) { if (e.key === "Enter") go(); });
    var reset = container.querySelector("#" + prefix + "-reset-btn");
    if (reset) reset.addEventListener("click", function () { state.keyword = ""; if (extra) extra(state); state.page = 1; reload(); });
  }
  function formatQty(value) {
    var num = Number(value);
    if (!isFinite(num)) return "—";
    return String(parseFloat(num.toFixed(6)));
  }
  function todayStr() {
    var d = new Date();
    var pad = function (n) { return n < 10 ? "0" + n : String(n); };
    return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate());
  }
  function statusTag(status) {
    var text = status === null || status === undefined || status === "" ? "—" : String(status);
    var cls = "tag--info";
    if (/^(DRAFT|CLOSED|BALANCED|MATCH|REVIEW_REQUIRED|PENDING_RELEASE|REJECTED)$/.test(text)) cls = "tag--muted";
    else if (/^(APPROVED|FINISHED|COMPLETED|POSTED|RELEASED|SHELVED)$/.test(text)) cls = "tag--ok";
    else if (/^(RECOUNT_REQUIRED|DIFF|RECOUNT_OPEN|PENDING)$/.test(text)) cls = "tag--danger";
    return '<span class="tag ' + cls + '">' + esc(text) + "</span>";
  }
  function whOptions(opts, includeEmpty) {
    var list = (opts.warehouses || []).map(function (w) { return { value: String(w.warehouse_id), label: (w.warehouse_code || "") + " " + (w.warehouse_name || "") }; });
    if (includeEmpty) list.unshift({ value: "", label: t("wmAllWarehouses") });
    return list;
  }
  function materialOptions(opts, includeEmpty) {
    var list = (opts.materials || []).map(function (m) { return { value: String(m.material_id), label: (m.material_code || "") + " " + (m.material_name || "") }; });
    if (includeEmpty) list.unshift({ value: "", label: "—" });
    return list;
  }
  async function loadLocationsByWarehouse(whId) {
    if (!whId) return [];
    var areasResp = await api("GET", "/api/v1/erp/wm/storagearea/list-by-warehouse/" + encodeURIComponent(whId));
    var out = [];
    var areas = areasResp.data || [];
    for (var i = 0; i < areas.length; i++) {
      var body = await api("GET", "/api/v1/erp/wm/storagelocation/list-by-area/" + encodeURIComponent(areas[i].area_id));
      (body.data || []).forEach(function (l) { out.push({ value: String(l.location_id), label: (l.location_code || "") + " " + (l.location_name || "") }); });
    }
    return out;
  }
  async function downloadXlsx(path, filename) {
    var url = root.apiBase + path + (path.indexOf("?") >= 0 ? "&" : "?") + "lang=" + encodeURIComponent(i18n.current());
    var res = await fetch(url, { method: "POST", headers: { Authorization: "Bearer " + root.state.token, "Content-Type": "application/json" }, body: "{}" });
    if (!res.ok) { var msg = "HTTP " + res.status; try { var j = await res.json(); msg = j.error || j.msg || msg; } catch (e) { /* ignore */ } throw new Error(msg); }
    var blob = await res.blob();
    var href = URL.createObjectURL(blob);
    var a = document.createElement("a");
    a.href = href; a.download = filename; document.body.appendChild(a); a.click(); document.body.removeChild(a);
    setTimeout(function () { URL.revokeObjectURL(href); }, 1000);
  }

  // ==================== 1. 收货入库 /wm/receive ====================
  var rvState = { page: 1, keyword: "", status: "" };

  async function renderReceives(container) {
    var opts = await fetchOptions();
    var query = "?page=" + rvState.page + "&pageSize=10&keyword=" + encodeURIComponent(rvState.keyword) + (rvState.status ? "&status=" + encodeURIComponent(rvState.status) : "");
    var body = await api("GET", "/api/v1/erp/wm/receive/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && rvState.page > 1) { rvState.page = 1; return renderReceives(container); }
    var reload = function () { return renderReceives(container); };
    var rows = items.map(function (r) {
      var st = String(r.status || "");
      var id = esc(String(r.receive_id));
      var actions = '<button type="button" class="btn-link" data-act="detail" data-id="' + id + '">' + esc(t("view")) + "</button>";
      if ((st === "DRAFT" || st === "REJECTED") && can("wm:receive:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + id + '">' + esc(t("edit")) + "</button>";
      if ((st === "DRAFT" || st === "REJECTED") && can("wm:receive:submit")) actions += '<button type="button" class="btn-link" data-act="submit" data-id="' + id + '">' + esc(t("wm3SubmitReceive")) + "</button>";
      if (st === "APPROVED" && can("wm:receive:shelf")) actions += '<button type="button" class="btn-link" data-act="shelf" data-id="' + id + '">' + esc(t("wm3ShelfReceive")) + "</button>";
      if (st === "SHELVED" && can("wm:receive:execute")) actions += '<button type="button" class="btn-link" data-act="execute" data-id="' + id + '">' + esc(t("wm3ExecuteReceive")) + "</button>";
      if ((st === "DRAFT" || st === "REJECTED") && can("wm:receive:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + id + '">' + esc(t("delete")) + "</button>";
      return "<tr>" +
        '<td class="mono">' + esc(r.receive_code || "—") + "</td>" +
        "<td>" + esc(r.receive_name || "—") + "</td>" +
        "<td>" + esc(r.vendor_name || "—") + "</td>" +
        "<td>" + esc((r.warehouse_code || "") + " " + (r.warehouse_name || "")) + "</td>" +
        '<td class="mono">' + esc(r.receive_date ? String(r.receive_date).slice(0, 10) : "—") + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        '<td class="num">' + esc((r.line_count === null || r.line_count === undefined ? 0 : r.line_count) + " / " + (r.detail_count === null || r.detail_count === undefined ? 0 : r.detail_count)) + "</td>" +
        '<td class="num">' + esc(formatQty(r.total_qty || 0)) + "</td>" +
        '<td class="actions-cell">' + actions + "</td></tr>";
    }).join("");
    var head = "";
    if (can("wm:receive:add")) head += '<button type="button" class="btn btn--primary" id="rv-new-btn">' + esc(t("wm3NewReceive")) + "</button>";
    if (can("wm:receive:export")) head += '<button type="button" class="btn" id="rv-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wm3ReceiveTitle"), t("wm3ReceiveDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="rv-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(rvState.keyword) + '">' +
      '<select class="select" id="rv-status-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") }, { value: "DRAFT", label: "DRAFT" }, { value: "APPROVED", label: "APPROVED" },
        { value: "SHELVED", label: "SHELVED" }, { value: "FINISHED", label: "FINISHED" },
      ], rvState.status) + "</select>" +
      '<button type="button" class="btn" id="rv-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="rv-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + "</th><th>" + esc(t("wm3ReceiveName")) + "</th><th>" + esc(t("wm3Vendor")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" +
      esc(t("wm3ReceiveDate")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("wm2LineCount")) + " / " + esc(t("wm2LineCount")) + "</th><th>" + esc(t("colQuantity")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("rv", rvState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#rv-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openReceiveEditor(opts, null, reload); });
    var expBtn = container.querySelector("#rv-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/receive/export?keyword=" + encodeURIComponent(rvState.keyword) + (rvState.status ? "&status=" + encodeURIComponent(rvState.status) : ""), "receives.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#rv-status-filter").addEventListener("change", function (e) { rvState.status = e.target.value; rvState.page = 1; reload(); });
    bindSearch(container, "rv", rvState, reload, function (s) { s.status = ""; });
    bindPager(container, "rv", rvState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.receive_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = byId[id];
        try {
          if (act === "detail") { openReceiveDetail(id); return; }
          if (act === "edit") { openReceiveEditor(opts, row, reload); return; }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/receive/" + encodeURIComponent(id));
            root.toast(t("deletedOk"), "success");
            await reload();
            return;
          }
          if (act === "submit") { openReceiveSubmit(id, row, reload); return; }
          if (act === "shelf") { openShelfModal(id, reload); return; }
          if (act === "execute") {
            await api("POST", "/api/v1/erp/wm/receive/execute/" + encodeURIComponent(id), {});
            root.toast(t("wm3ExecuteDone"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openReceiveDetail(id) {
    var res = await api("GET", "/api/v1/erp/wm/receive/" + encodeURIComponent(id));
    var d = res.data || {};
    var lines = d.lines || [];
    var lineRows = lines.map(function (l) {
      var main = "<tr><td class=\"mono\">" + esc(l.material_code || "—") + "</td><td>" + esc(l.material_name || "—") + '</td><td class="num">' + esc(formatQty(l.quantity_received || 0)) + '</td><td class="mono">' + esc(l.batch_code || "—") + '</td><td class="mono">' + esc((l.location_code || "—")) + '</td><td>' + esc(l.remark || "—") + "</td></tr>";
      var details = (l.details || []).map(function (dt) {
        return '<tr style="background:var(--bg-subtle,#f8fafc)"><td class="mono">↳ ' + esc(dt.material_code || "—") + "</td><td>" + esc(t("wm3ShelfLocation")) + '</td><td class="num">' + esc(formatQty(dt.quantity || 0)) + '</td><td class="mono">' + esc(dt.batch_code || "—") + '</td><td class="mono">' + esc(dt.location_code || "—") + (dt.sn_code ? " / " + esc(dt.sn_code) : "") + '</td><td>' + esc(dt.remark || "—") + "</td></tr>";
      }).join("");
      return main + details;
    }).join("");
    root.openModal({
      title: t("wm3DetailReceive") + " · " + (d.receive_code || ""), size: "lg",
      body: '<div class="detail-grid" style="margin-bottom:8px">' +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wm3ReceiveName")) + '</span><span class="detail-value">' + esc(d.receive_name || "—") + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value">' + statusTag(d.status) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("colWarehouse")) + '</span><span class="detail-value">' + esc((d.warehouse_code || "") + " " + (d.warehouse_name || "")) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wm3Vendor")) + '</span><span class="detail-value">' + esc(d.vendor_name || "—") + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wm3PurCode")) + '</span><span class="detail-value mono">' + esc(d.pur_code || "—") + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wm3ProcId")) + '</span><span class="detail-value mono">' + esc(d.attr1 || "—") + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wm2Counted")) + '</span><span class="detail-value">' + esc((d.line_count || 0) + " / " + (d.detail_count || 0)) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wmArrivalDate")) + '</span><span class="detail-value mono">' + esc(d.receive_date ? String(d.receive_date).slice(0, 10) : "—") + "</span></div></div>" +
        '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("wm3QtyReceived")) + "</th><th>" + esc(t("colBatchCode")) + "</th><th>" + esc(t("colLocation")) + "</th><th>" + esc(t("colRemark")) + "</th></tr></thead><tbody>" +
        (lineRows || '<tr><td colspan="6" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>",
      footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
    });
  }

  function lineRowHtml(opts, line) {
    line = line || {};
    return '<div class="rv-line" style="display:flex;gap:8px;align-items:center;margin-bottom:6px">' +
      '<select class="select rv-line-material" style="flex:2">' + optionsHtml(materialOptions(opts, false), line.material_id || "") + "</select>" +
      '<input class="input input--num rv-line-qty" style="flex:1" inputmode="decimal" placeholder="' + esc(t("wm3QtyReceived")) + '" value="' + esc(line.quantity_received !== undefined && line.quantity_received !== null ? formatQty(line.quantity_received) : "1") + '">' +
      '<input class="input rv-line-batch" style="flex:1" placeholder="' + esc(t("colBatchCode")) + '" value="' + esc(line.batch_code || "") + '">' +
      '<input class="input rv-line-remark" style="flex:1" placeholder="' + esc(t("colRemark")) + '" value="' + esc(line.remark || "") + '">' +
      '<button type="button" class="btn btn--sm rv-line-remove">×</button></div>';
  }

  async function openReceiveEditor(opts, row, onDone) {
    var isEdit = !!row;
    var detail = row;
    if (isEdit) {
      try { detail = (await api("GET", "/api/v1/erp/wm/receive/" + encodeURIComponent(String(row.receive_id)))).data || row; } catch (e) { detail = row; }
    }
    var lines = (detail && detail.lines) || [];
    var modal = root.openModal({
      title: isEdit ? t("wm3EditReceive") : t("wm3NewReceive"), size: "lg",
      body: '<div class="form-grid">' +
        fieldHtml(t("wm3ReceiveName"), '<input class="input" id="rv2-name" value="' + esc(detail ? detail.receive_name || "" : "") + '">', { required: true }) +
        fieldHtml(t("colWarehouse"), selectHtml("rv2-wh", whOptions(opts, false), detail ? detail.warehouse_id : ""), { required: true }) +
        fieldHtml(t("wm3Vendor"), '<input class="input" id="rv2-vendor" value="' + esc(detail ? detail.vendor_name || "" : "") + '">') +
        fieldHtml(t("wm3PurCode"), '<input class="input" id="rv2-pur" value="' + esc(detail ? detail.pur_code || "" : "") + '">') +
        fieldHtml(t("wm3ReceiveDate"), '<input class="input" type="date" id="rv2-date" value="' + esc(detail && detail.receive_date ? String(detail.receive_date).slice(0, 10) : todayStr()) + '">') +
        fieldHtml(t("wm3SelectFlow"), '<input class="input input--num" id="rv2-flow" inputmode="numeric" value="' + esc(detail && detail.select_flow_id ? detail.select_flow_id : 1) + '">') +
        fieldHtml(t("colRemark"), '<input class="input" id="rv2-remark" value="' + esc(detail ? detail.remark || "" : "") + '">', { full: true }) +
        '</div><div class="field-row field-row--full" style="margin-top:10px"><span class="field-label">' + esc(t("wmLines")) + '</span>' +
        '<div id="rv2-lines">' + (lines.length ? lines.map(function (l) { return lineRowHtml(opts, l); }).join("") : lineRowHtml(opts, {})) + "</div>" +
        '<button type="button" class="btn btn--sm" id="rv2-add-line">+ ' + esc(t("wm3AddLine")) + "</button></div>" +
        '<p class="modal-error" id="rv2-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "rv2-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#rv2-error"); errEl.textContent = "";
            var lineEls = h.body.querySelectorAll(".rv-line");
            var payloadLines = [];
            for (var i = 0; i < lineEls.length; i++) {
              var mid = lineEls[i].querySelector(".rv-line-material").value;
              var qty = lineEls[i].querySelector(".rv-line-qty").value.trim();
              if (!mid) continue;
              if (!qty) { errEl.textContent = t("billRequired"); return; }
              payloadLines.push({ materialId: mid, quantityReceived: qty, batchCode: lineEls[i].querySelector(".rv-line-batch").value.trim(), remark: lineEls[i].querySelector(".rv-line-remark").value.trim() });
            }
            var payload = {
              receiveName: h.body.querySelector("#rv2-name").value.trim(),
              warehouseId: h.body.querySelector("#rv2-wh").value,
              vendorName: h.body.querySelector("#rv2-vendor").value.trim(),
              purCode: h.body.querySelector("#rv2-pur").value.trim(),
              receiveDate: h.body.querySelector("#rv2-date").value,
              selectFlowId: h.body.querySelector("#rv2-flow").value.trim() || null,
              remark: h.body.querySelector("#rv2-remark").value.trim(),
              lines: payloadLines,
            };
            if (!payload.receiveName || !payload.warehouseId || payloadLines.length === 0) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/wm/receive", Object.assign({ receiveId: detail.receive_id, purId: detail.pur_id, purCode: detail.pur_code, vendorId: detail.vendor_id, vendorCode: detail.vendor_code }, payload));
              else await api("POST", "/api/v1/erp/wm/receive", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    var addBtn = modal.body.querySelector("#rv2-add-line");
    if (addBtn) addBtn.addEventListener("click", function () {
      var wrap = modal.body.querySelector("#rv2-lines");
      var tmp = document.createElement("div");
      tmp.innerHTML = lineRowHtml(opts, {});
      wrap.appendChild(tmp.firstChild);
    });
    modal.body.addEventListener("click", function (e) {
      if (e.target && e.target.classList && e.target.classList.contains("rv-line-remove")) {
        var rowEl = e.target.closest(".rv-line");
        if (rowEl) rowEl.parentNode.removeChild(rowEl);
      }
    });
  }

  function openReceiveSubmit(id, row, onDone) {
    root.openModal({
      title: t("wm3SubmitReceive"),
      body: '<div class="form-grid">' + fieldHtml(t("wmFlowId"), '<input class="input input--num" id="rv2s-flow" inputmode="numeric" value="' + esc(row && row.select_flow_id ? row.select_flow_id : 1) + '">', { required: true }) + '</div><p class="modal-error" id="rv2s-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("wm3SubmitReceive"), kind: "primary", id: "rv2s-run",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#rv2s-error"); errEl.textContent = "";
            var flow = h.body.querySelector("#rv2s-flow").value.trim();
            if (!flow) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/receive/" + encodeURIComponent(id) + "/submit", { selectFlowId: flow });
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  async function openShelfModal(id, onDone) {
    var res = await api("GET", "/api/v1/erp/wm/receive/" + encodeURIComponent(id));
    var d = res.data || {};
    var lines = d.lines || [];
    var locations = await loadLocationsByWarehouse(d.warehouse_id);
    var locOpts = optionsHtml(locations, locations[0] ? locations[0].value : "");
    var body = lines.map(function (l) {
      return '<tr class="rv-shelf-row" data-line-id="' + esc(String(l.line_id)) + '"><td class="mono">' + esc(l.material_code || "") + " " + esc(l.material_name || "") + '</td><td class="num">' + esc(formatQty(l.quantity_received || 0)) + '</td><td><select class="select rv-shelf-loc">' + locOpts + "</select></td></tr>";
    }).join("");
    root.openModal({
      title: t("wm3ShelfReceive") + " · " + (d.receive_code || ""), size: "lg",
      body: '<p class="panel-note" style="margin-bottom:6px">' + esc(t("wm3ShelfLocation")) + "</p>" +
        '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterial")) + "</th><th>" + esc(t("wm3QtyReceived")) + "</th><th>" + esc(t("wm3ShelfLocation")) + "</th></tr></thead><tbody>" + body + "</tbody></table></div>" +
        '<p class="modal-error" id="rvsh-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("wm3ShelfReceive"), kind: "primary", id: "rvsh-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#rvsh-error"); errEl.textContent = "";
            var rowsEls = h.body.querySelectorAll(".rv-shelf-row");
            var payloadLines = [];
            for (var i = 0; i < rowsEls.length; i++) {
              var loc = rowsEls[i].querySelector(".rv-shelf-loc").value;
              if (!loc) { errEl.textContent = t("wm3ShelfLocation"); return; }
              payloadLines.push({ lineId: rowsEls[i].getAttribute("data-line-id"), locationId: loc });
            }
            btn.disabled = true;
            try {
              await api("PUT", "/api/v1/erp/wm/receive/shelf/" + encodeURIComponent(id), { lines: payloadLines });
              root.toast(t("wm3ShelfDone"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }
  root.registerPage("erp/wm_receive/index", renderReceives);

  // ==================== 2. PDA 作业台 /wm/pda ====================
  async function renderPdaWorkbench(container) {
    var opts = await fetchOptions();
    var results = await Promise.all([
      api("GET", "/api/v1/app/pda/todo/summary"),
      api("GET", "/api/v1/app/pda/basedata/sync"),
      api("GET", "/api/v1/app/pda/wm/receive/todo?page=1&pageSize=20"),
      api("GET", "/api/v1/app/pda/wm/stocktaking/todo?page=1&pageSize=20"),
    ]);
    var summary = results[0].data || {};
    var base = results[1].data || {};
    var recvTodo = (results[2].data || {});
    var stTodo = (results[3].data || {});
    var recvItems = recvTodo.items || [];
    var stItems = stTodo.items || [];
    var cards = [
      ["wm3ReceiveTodo", summary.receive || 0], ["wm3StocktakingTodo", summary.stocktaking || 0],
      ["wm3TodoSummary", summary.total || 0],
    ].map(function (c) {
      return '<div class="panel" style="flex:1;min-width:150px;padding:14px"><div class="panel-note">' + esc(t(c[0])) + '</div><div style="font-size:26px;font-weight:600">' + esc(c[1]) + "</div></div>";
    }).join("");
    var recvRows = recvItems.map(function (r) {
      return '<tr><td class="mono">' + esc(r.receive_code || "—") + "</td><td>" + esc(r.receive_name || "—") + "</td><td>" + esc((r.warehouse_code || "") + " " + (r.warehouse_name || "")) + "</td><td>" + statusTag(r.status) + '</td><td class="num">' + esc(formatQty(r.total_qty || 0)) + "</td></tr>";
    }).join("");
    var stRows = stItems.map(function (r) {
      return '<tr><td class="mono">' + esc(r.plan_code || "—") + "</td><td>" + esc(r.plan_name || "—") + "</td><td>" + esc((r.warehouse_code || "") + " " + (r.warehouse_name || "")) + "</td><td>" + statusTag(r.status) + '</td><td class="num">' + esc((r.counted_count || 0) + " / " + (r.line_count || 0)) + "</td></tr>";
    }).join("");
    var head = "";
    if (can("wm:basedata:sync")) head += '<button type="button" class="btn btn--primary" id="pda-sync-btn">' + esc(t("wm3SyncBase")) + "</button>";
    container.innerHTML =
      pageHead(t("wm3PdaTitle"), t("wm3PdaDesc"), head) +
      '<div style="display:flex;gap:12px;flex-wrap:wrap;margin-bottom:14px">' + cards + "</div>" +
      '<section class="panel" style="margin-bottom:14px"><div class="toolbar"><div class="toolbar-group"><strong>' + esc(t("wm3BaseInfo")) + "</strong></div>" +
      '<span class="panel-note">' + esc(t("wm3LastSync")) + " " + esc(base.server_time ? String(base.server_time).slice(0, 19).replace("T", " ") : "—") + "</span></div>" +
      '<div class="detail-grid">' +
      '<div class="detail-item"><span class="detail-label">' + esc(t("wm3MaterialCount")) + '</span><span class="detail-value num" id="pda-mat-count">' + esc(base.material_count || 0) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("wm3WarehouseCount")) + '</span><span class="detail-value num" id="pda-wh-count">' + esc(base.warehouse_count || 0) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("wm3LocationCount")) + '</span><span class="detail-value num" id="pda-loc-count">' + esc(base.location_count || 0) + "</span></div></div></section>" +
      '<section class="panel" style="margin-bottom:14px"><div class="toolbar"><div class="toolbar-group"><strong>' + esc(t("wm3ReceiveTodo")) + "</strong></div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: recvTodo.total || 0 })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + "</th><th>" + esc(t("wm3ReceiveName")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("colQuantity")) + "</th></tr></thead><tbody>" +
      (recvRows || '<tr><td colspan="5" class="empty">' + esc(t("wm3NoReceiveTodo")) + "</td></tr>") + "</tbody></table></div></section>" +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group"><strong>' + esc(t("wm3StocktakingTodo")) + "</strong></div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: stTodo.total || 0 })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + "</th><th>" + esc(t("wm2PlanDetail")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("wm2Counted")) + "</th></tr></thead><tbody>" +
      (stRows || '<tr><td colspan="5" class="empty">' + esc(t("wm3NoStocktakingTodo")) + "</td></tr>") + "</tbody></table></div></section>";
    var syncBtn = container.querySelector("#pda-sync-btn");
    if (syncBtn) syncBtn.addEventListener("click", async function () {
      syncBtn.disabled = true;
      try {
        var res = await api("GET", "/api/v1/app/pda/basedata/sync");
        var b = res.data || {};
        container.querySelector("#pda-mat-count").textContent = String(b.material_count || 0);
        container.querySelector("#pda-wh-count").textContent = String(b.warehouse_count || 0);
        container.querySelector("#pda-loc-count").textContent = String(b.location_count || 0);
        root.toast(t("wm3Synced", { m: b.material_count || 0, w: b.warehouse_count || 0, l: b.location_count || 0 }), "success");
      } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); } finally { syncBtn.disabled = false; }
    });
  }
  root.registerPage("erp/wm_pda/index", renderPdaWorkbench);
})();
