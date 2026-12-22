(function () {
  "use strict";

  // Day 19 / Batch B-4：erp/wm 第四批页面（生产发料 / 生产入库 / 批次台账）
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var can = function (perm) { return root.can ? root.can(perm) : true; };

  var WM4_TEXTS = {
    wm4IssueTitle: ["生产发料", "Production Issue", "Emissão de Produção", "Émission de production", "پروڈکشن ایشو", "উৎপাদন ইস্যু"],
    wm4IssueDesc: ["按工单物料需求发料：支持 BOM 带出领料行、多次部分领料、FEFO 扣减与可用库存参考。", "Issue materials to work orders with BOM lines, partial issues and FEFO availability.", "Emita materiais para ordens com linhas BOM, emissões parciais e disponibilidade FEFO.", "Émettez des matières vers les ordres avec lignes BOM, émissions partielles et disponibilité FEFO.", "ورک آرڈرز کو مٹیریل جاری کریں: BOM لائنیں، جزوی ایشو اور FEFO دستیابی کے ساتھ۔", "ওয়ার্ক অর্ডারে উপাদান ইস্যু করুন: BOM সারি, আংশিক ইস্যু ও FEFO প্রাপ্যতাসহ।"],
    wm4RecptTitle: ["生产入库", "Production Receipt", "Recebimento de Produção", "Réception de production", "پروڈکشن رسید", "উৎপাদন গ্রহণ"],
    wm4RecptDesc: ["完工成品入库：按工单待入库量创建草稿、自动登记成品批次并过账 PRODUCTION_IN。", "Receive finished goods: draft from work order ready quantity, auto batch and PRODUCTION_IN posting.", "Receba produtos acabados: rascunho pela quantidade pronta, lote automático e PRODUCTION_IN.", "Réceptionnez les produits finis : brouillon selon quantité prête, lot auto et écriture PRODUCTION_IN.", "تیار مصنوعات وصول کریں: ورک آرڈر مقدار، خودکار بیچ اور PRODUCTION_IN پوسٹنگ۔", "সমাপ্ত পণ্য গ্রহণ করুন: ওয়ার্ক অর্ডার প্রস্তুত পরিমাণ, স্বয়ংক্রিয় ব্যাচ ও PRODUCTION_IN পোস্টিং।"],
    wm4BatchTitle: ["批次台账", "Batch Ledger", "Livro de Lotes", "Registre des lots", "بیچ لیجر", "ব্যাচ লেজার"],
    wm4BatchDesc: ["批次登记（规则发号 / 命令幂等）、状态与效期维护、过期校验与批次标签。", "Batch registration with rule numbering and command replay, status/expiry maintenance, expiry check and labels.", "Registro de lotes com numeração por regra e replay, status/validade, verificação e etiquetas.", "Enregistrement de lots avec numérotation par règle, statut/validité, contrôle d'expiration et étiquettes.", "اصول کے مطابق بیچ رجسٹریشن، حالت/میعاد دیکھ بھال، میعاد جانچ اور لیبل۔", "নিয়ম অনুযায়ী ব্যাচ নিবন্ধন, অবস্থা/মেয়াদ রক্ষণাবেক্ষণ, মেয়াদ পরীক্ষা ও লেবেল।"],
    wm4NewIssue: ["新增发料单", "New issue", "Nova emissão", "Nouvelle émission", "نئی ایشو", "নতুন ইস্যু"],
    wm4EditIssue: ["编辑发料单", "Edit issue", "Editar emissão", "Modifier l'émission", "ایشو میں ترمیم", "ইস্যু সম্পাদনা"],
    wm4ExecuteIssue: ["执行领料", "Execute issue", "Executar emissão", "Exécuter l'émission", "ایشو لاگو کریں", "ইস্যু সম্পাদন"],
    wm4IssueDone: ["领料过账完成", "Issue posted", "Emissão lançada", "Émission validée", "ایشو پوسٹ ہو گئی", "ইস্যু পোস্ট হয়েছে"],
    wm4LoadWoLines: ["带出工单BOM行", "Load WO BOM lines", "Carregar linhas BOM", "Charger lignes BOM", "BOM لائنیں لوڈ کریں", "BOM সারি লোড করুন"],
    wm4WoId: ["工单ID", "Work order ID", "ID da ordem", "ID de l'ordre", "ورک آرڈر آئی ڈی", "ওয়ার্ক অর্ডার আইডি"],
    wm4CurrentQty: ["本次领料量", "Current qty", "Qtd. atual", "Qté actuelle", "موجودہ مقدار", "বর্তমান পরিমাণ"],
    wm4IssuedQty: ["已领数量", "Issued qty", "Qtd. emitida", "Qté émise", "جاری مقدار", "ইস্যুকৃত পরিমাণ"],
    wm4ShortQty: ["欠领数量", "Short qty", "Qtd. faltante", "Qté manquante", "کم مقدار", "ঘাটতি পরিমাণ"],
    wm4ReqDetail: ["需求明细ID", "Requirement detail ID", "ID do detalhe", "ID détail", "ضرورت تفصیل آئی ڈی", "প্রয়োজন বিবরণ আইডি"],
    wm4LoadWoFirst: ["请先加载工单BOM行或添加物料行", "Load work order BOM lines or add material lines first", "Carregue linhas BOM ou adicione materiais primeiro", "Chargez les lignes BOM ou ajoutez des matières d'abord", "پہلے ورک آرڈر BOM لائنیں لوڈ کریں یا مٹیریل شامل کریں", "আগে ওয়ার্ক অর্ডার BOM সারি লোড করুন বা উপাদান যোগ করুন"],
    wm4IssueDetail: ["发料明细", "Issue detail", "Detalhe da emissão", "Détail de l'émission", "ایشو تفصیل", "ইস্যু বিবরণ"],
    wm4NewRecpt: ["新增生产入库", "New receipt", "Novo recebimento", "Nouvelle réception", "نئی رسید", "নতুন গ্রহণ"],
    wm4EditRecpt: ["编辑生产入库", "Edit receipt", "Editar recebimento", "Modifier la réception", "رسید میں ترمیم", "গ্রহণ সম্পাদনা"],
    wm4ExecuteRecpt: ["执行入库", "Execute receipt", "Executar recebimento", "Exécuter la réception", "رسید لاگو کریں", "গ্রহণ সম্পাদন"],
    wm4OrdinaryRecpt: ["普通执行", "Ordinary execute", "Execução comum", "Exécution ordinaire", "عام اجراء", "সাধারণ সম্পাদন"],
    wm4RecptDone: ["生产入库过账完成", "Production receipt posted", "Recebimento lançado", "Réception validée", "پروڈکشن رسید پوسٹ ہو گئی", "উৎপাদন গ্রহণ পোস্ট হয়েছে"],
    wm4RecptOnlyDraft: ["仅草稿生产入库单可编辑/删除/执行", "Only draft receipts can be edited, deleted or executed", "Apenas rascunhos podem ser editados/excluídos/executados", "Seuls les brouillons sont modifiables/supprimables/exécutables", "صرف ڈرافٹ رسیدیں قابل ترمیم/حذف/اجراء ہیں", "শুধু খসড়া গ্রহণ সম্পাদনা/মুছে ফেলা/সম্পাদন করা যায়"],
    wm4RecptDetail: ["生产入库详情", "Receipt detail", "Detalhe do recebimento", "Détail de la réception", "رسید تفصیل", "গ্রহণ বিবরণ"],
    wm4BatchQty: ["批次数量", "Batch qty", "Qtd. do lote", "Qté du lot", "بیچ مقدار", "ব্যাচ পরিমাণ"],
    wm4VendorBatch: ["供应商批号", "Vendor batch", "Lote do fornecedor", "Lot fournisseur", "سپلائر بیچ", "সরবরাহকারী ব্যাচ"],
    wm4NewBatch: ["新增批次登记", "Register batch", "Registrar lote", "Enregistrer lot", "بیچ رجسٹر کریں", "ব্যাচ নিবন্ধন"],
    wm4BatchCreated: ["批次登记成功", "Batch registered", "Lote registrado", "Lot enregistré", "بیچ رجسٹر ہو گیا", "ব্যাচ নিবন্ধিত"],
    wm4BatchDetail: ["批次详情", "Batch detail", "Detalhe do lote", "Détail du lot", "بیچ تفصیل", "ব্যাচ বিবরণ"],
    wm4BatchLabel: ["批次标签", "Batch label", "Etiqueta do lote", "Étiquette du lot", "بیچ لیبل", "ব্যাচ লেবেল"],
    wm4BatchStatus: ["状态变更", "Change status", "Alterar status", "Changer statut", "حالت تبدیل کریں", "অবস্থা পরিবর্তন"],
    wm4CheckExpiry: ["校验过期", "Check expiry", "Verificar validade", "Vérifier expiration", "میعاد جانچیں", "মেয়াদ পরীক্ষা"],
    wm4ExpiredDone: ["过期批次已标记：{n}", "Expired batches marked: {n}", "Lotes expirados marcados: {n}", "Lots expirés marqués : {n}", "میعاد گزرے بیچ نشان زد: {n}", "মেয়াদোত্তীর্ণ ব্যাচ চিহ্নিত: {n}"],
    wm4SelectBatchStatus: ["选择批次状态", "Select batch status", "Selecione o status", "Choisir le statut", "بیچ حالت منتخب کریں", "ব্যাচ অবস্থা নির্বাচন করুন"],
    wm4BatchStatusDone: ["批次状态已更新", "Batch status updated", "Status do lote atualizado", "Statut du lot mis à jour", "بیچ حالت تبدیل ہو گئی", "ব্যাচ অবস্থা হালনাগাদ হয়েছে"],
    wm4SnList: ["标签编码", "Label code", "Código", "Code", "کوڈ", "কোড"],
    wm4Issuer: ["发料人", "Issuer", "Emissor", "Émetteur", "جاری کنندہ", "ইস্যুকারী"],
    wm4BatchCode: ["批次号", "Batch code", "Código do lote", "Code du lot", "بیچ کوڈ", "ব্যাচ কোড"],
    wm4ProdDate: ["生产日期", "Production date", "Data de produção", "Date de production", "تیاری کی تاریخ", "উৎপাদন তারিখ"],
    wm4ExpiryDate: ["有效期至", "Expiry date", "Validade", "Date d'expiration", "میعاد ختم", "মেয়াদ শেষ"],
    wm4ReceivedQty: ["已收数量", "Received qty", "Qtd. recebida", "Qté reçue", "موصول مقدار", "গৃহীত পরিমাণ"],
    wm4SourceDoc: ["来源单据", "Source document", "Documento de origem", "Document source", "ماخذ دستاویز", "উৎস দাখিল"],
    wm4MaterialSpec: ["规格", "Spec", "Especificação", "Spécification", "تفصیل", "স্পেসিফিকেশন"]
  };
  (function () {
    var codes = ["zh", "en", "pt", "fr", "ur", "bn"];
    var dict = { zh: {}, en: {}, pt: {}, fr: {}, ur: {}, bn: {} };
    Object.keys(WM4_TEXTS).forEach(function (key) { codes.forEach(function (code, idx) { dict[code][key] = WM4_TEXTS[key][idx]; }); });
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
    if (/^(DRAFT|CLOSED|CANCELLED|INACTIVE|PENDING)$/.test(text)) cls = "tag--muted";
    else if (/^(COMPLETED|EXECUTED|EXECUTING|ISSUED|ACTIVE)$/.test(text)) cls = "tag--ok";
    else if (/^(PARTIAL|LOCKED|EXPIRED|REJECTED)$/.test(text)) cls = "tag--danger";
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
  function detailItem(label, valueHtml) {
    return '<div class="detail-item"><span class="detail-label">' + esc(label) + '</span><span class="detail-value">' + valueHtml + "</span></div>";
  }

  // ==================== 1. 生产发料 /wm/production-issue ====================
  var piState = { page: 1, keyword: "", status: "" };

  function issueLineRowHtml(opts, line) {
    line = line || {};
    return '<div class="pi-line" style="display:flex;gap:8px;align-items:center;margin-bottom:6px;flex-wrap:wrap" data-line-id="' + esc(line.line_id || "") + '" data-req-detail="' + esc(line.requirement_detail_id || "") + '" data-uom="' + esc(line.base_uom_id || "") + '">' +
      '<select class="select pi-line-material" style="flex:2;min-width:160px">' + optionsHtml(materialOptions(opts, false), line.material_id || "") + "</select>" +
      '<input class="input input--num pi-line-qty" style="flex:1;min-width:80px" inputmode="decimal" placeholder="' + esc(t("colQuantity")) + '" value="' + esc(line.quantity !== undefined && line.quantity !== null ? formatQty(line.quantity) : "1") + '">' +
      '<input class="input input--num pi-line-current" style="flex:1;min-width:80px" inputmode="decimal" placeholder="' + esc(t("wm4CurrentQty")) + '" value="' + esc(line.current_qty !== undefined && line.current_qty !== null ? formatQty(line.current_qty) : (line.quantity !== undefined ? formatQty(line.quantity) : "1")) + '">' +
      '<input class="input pi-line-remark" style="flex:1;min-width:100px" placeholder="' + esc(t("colRemark")) + '" value="' + esc(line.remark || "") + '">' +
      '<button type="button" class="btn btn--sm pi-line-remove">×</button></div>';
  }

  async function renderProdIssues(container) {
    var opts = await fetchOptions();
    var q = "?page=" + piState.page + "&pageSize=10&keyword=" + encodeURIComponent(piState.keyword) + (piState.status ? "&status=" + encodeURIComponent(piState.status) : "");
    var body = await api("GET", "/api/v1/erp/wm/productionissue/list" + q);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && piState.page > 1) { piState.page = 1; return renderProdIssues(container); }
    var reload = function () { return renderProdIssues(container); };
    var rows = items.map(function (r) {
      var st = String(r.status || "");
      var id = esc(String(r.issue_id));
      var actions = '<button type="button" class="btn-link" data-act="detail" data-id="' + id + '">' + esc(t("view")) + "</button>";
      if ((st === "CREATED" || st === "PARTIAL") && can("wm:productionissue:edit")) {
        actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + id + '">' + esc(t("edit")) + "</button>";
        actions += '<button type="button" class="btn-link" data-act="execute" data-id="' + id + '">' + esc(t("wm4ExecuteIssue")) + "</button>";
      }
      if (st === "CREATED" && can("wm:productionissue:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + id + '">' + esc(t("delete")) + "</button>";
      return "<tr>" +
        '<td class="mono">' + esc(r.issue_code || "—") + "</td>" +
        "<td>" + esc(r.wo_no || "—") + "</td>" +
        "<td>" + esc((r.warehouse_code || "") + " " + (r.warehouse_name || "")) + "</td>" +
        '<td class="mono">' + esc(r.issue_date ? String(r.issue_date).slice(0, 10) : "—") + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        '<td class="num">' + esc(formatQty(r.total_qty || 0)) + "</td>" +
        "<td>" + esc(r.issuer_name || "—") + "</td>" +
        '<td class="actions-cell">' + actions + "</td></tr>";
    }).join("");
    var head = "";
    if (can("wm:productionissue:add")) head += '<button type="button" class="btn btn--primary" id="pi-new-btn">' + esc(t("wm4NewIssue")) + "</button>";
    if (can("wm:productionissue:export")) head += '<button type="button" class="btn" id="pi-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wm4IssueTitle"), t("wm4IssueDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="pi-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(piState.keyword) + '">' +
      '<select class="select" id="pi-status-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") }, { value: "CREATED", label: "CREATED" }, { value: "PARTIAL", label: "PARTIAL" }, { value: "COMPLETED", label: "COMPLETED" },
      ], piState.status) + "</select>" +
      '<button type="button" class="btn" id="pi-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="pi-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + "</th><th>" + esc(t("wm4WoId")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" +
      esc(t("wmArrivalDate")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("colQuantity")) + "</th><th>" + esc(t("wm4Issuer")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("pi", piState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#pi-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openIssueEditor(opts, null, reload); });
    var expBtn = container.querySelector("#pi-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/productionissue/export?keyword=" + encodeURIComponent(piState.keyword) + (piState.status ? "&status=" + encodeURIComponent(piState.status) : ""), "production-issues.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#pi-status-filter").addEventListener("change", function (e) { piState.status = e.target.value; piState.page = 1; reload(); });
    bindSearch(container, "pi", piState, reload, function (s) { s.status = ""; });
    bindPager(container, "pi", piState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.issue_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        try {
          if (act === "detail") { openIssueDetail(id); return; }
          if (act === "edit") { openIssueEditor(opts, byId[id], reload); return; }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/productionissue/" + encodeURIComponent(id));
            root.toast(t("deletedOk"), "success");
            await reload();
            return;
          }
          if (act === "execute") {
            await api("PUT", "/api/v1/erp/wm/productionissue/execute/" + encodeURIComponent(id));
            root.toast(t("wm4IssueDone"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openIssueDetail(id) {
    var res = await api("GET", "/api/v1/erp/wm/productionissue/" + encodeURIComponent(id));
    var d = res.data || {};
    var lines = d.lines || [];
    var lineRows = lines.map(function (l) {
      return "<tr><td class=\"mono\">" + esc(l.material_code || "—") + "</td><td>" + esc(l.material_name || "—") + '</td>' +
        '<td class="num">' + esc(formatQty(l.required_qty || 0)) + '</td><td class="num">' + esc(formatQty(l.issued_qty || 0)) + '</td>' +
        '<td class="num">' + esc(formatQty(l.short_qty || 0)) + '</td><td class="num">' + esc(formatQty(l.current_qty || 0)) + '</td>' +
        '<td class="mono">' + esc(l.requirement_detail_id || "—") + "</td><td>" + statusTag(l.line_status) + "</td></tr>";
    }).join("");
    root.openModal({
      title: t("wm4IssueDetail") + " · " + (d.issue_code || ""), size: "lg",
      body: '<div class="detail-grid" style="margin-bottom:8px">' +
        detailItem(t("wm4WoId"), esc((d.wo_no || "—") + " / " + (d.wo_id || "—"))) +
        detailItem(t("colStatus"), statusTag(d.status)) +
        detailItem(t("colWarehouse"), esc((d.warehouse_code || "") + " " + (d.warehouse_name || ""))) +
        detailItem(t("wmArrivalDate"), esc(d.issue_date ? String(d.issue_date).slice(0, 10) : "—")) +
        detailItem(t("colQuantity"), esc(formatQty(d.total_qty || 0))) +
        detailItem(t("colRemark"), esc(d.remark || "—")) + "</div>" +
        '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colQuantity")) + "</th><th>" +
        esc(t("wm4IssuedQty")) + "</th><th>" + esc(t("wm4ShortQty")) + "</th><th>" + esc(t("wm4CurrentQty")) + "</th><th>" + esc(t("wm4ReqDetail")) + "</th><th>" + esc(t("colStatus")) + "</th></tr></thead><tbody>" +
        (lineRows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>",
      footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
    });
  }

  async function openIssueEditor(opts, row, onDone) {
    var isEdit = !!row;
    var detail = row;
    if (isEdit) {
      try { detail = (await api("GET", "/api/v1/erp/wm/productionissue/" + encodeURIComponent(String(row.issue_id)))).data || row; } catch (e) { detail = row; }
    }
    var lines = (detail && detail.lines) || [];
    if (lines.length === 0 && !isEdit) lines = [];
    var modal = root.openModal({
      title: isEdit ? t("wm4EditIssue") : t("wm4NewIssue"), size: "lg",
      body: '<div class="form-grid">' +
        fieldHtml(t("wm4WoId"), '<input class="input input--num" id="pi2-wo" inputmode="numeric" value="' + esc(detail && detail.wo_id ? detail.wo_id : "") + '">' +
          (isEdit ? "" : '<button type="button" class="btn btn--sm" id="pi2-load-wo" style="margin-top:6px">' + esc(t("wm4LoadWoLines")) + "</button>")) +
        fieldHtml(t("colWarehouse"), selectHtml("pi2-wh", whOptions(opts, false), detail ? detail.warehouse_id : ""), { required: true }) +
        fieldHtml(t("wmArrivalDate"), '<input class="input" type="date" id="pi2-date" value="' + esc(detail && detail.issue_date ? String(detail.issue_date).slice(0, 10) : todayStr()) + '">') +
        fieldHtml(t("wm4Issuer"), '<input class="input" id="pi2-issuer" value="' + esc(detail ? detail.issuer_name || "" : "") + '" placeholder="' + esc(t("wm4Issuer")) + '">') +
        fieldHtml(t("colRemark"), '<input class="input" id="pi2-remark" value="' + esc(detail ? detail.remark || "" : "") + '">', { full: true }) +
        '</div><div class="field-row field-row--full" style="margin-top:10px"><span class="field-label">' + esc(t("wmLines")) + "</span>" +
        '<div id="pi2-lines">' + lines.map(function (l) { return issueLineRowHtml(opts, l); }).join("") + "</div>" +
        '<button type="button" class="btn btn--sm" id="pi2-add-line">+ ' + esc(t("wm3AddLine")) + "</button></div>" +
        '<p class="modal-error" id="pi2-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "pi2-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#pi2-error"); errEl.textContent = "";
            var lineEls = h.body.querySelectorAll(".pi-line");
            if (lineEls.length === 0) { errEl.textContent = t("wm4LoadWoFirst"); return; }
            var whId = h.body.querySelector("#pi2-wh").value;
            if (!whId) { errEl.textContent = t("billRequired"); return; }
            var payloadLines = [];
            for (var i = 0; i < lineEls.length; i++) {
              var el = lineEls[i];
              var mid = el.querySelector(".pi-line-material").value;
              var qty = el.querySelector(".pi-line-qty").value.trim();
              var cur = el.querySelector(".pi-line-current").value.trim() || qty;
              if (!mid) continue;
              var lineObj = { materialId: mid, quantity: qty, requiredQty: qty, currentQty: cur, remark: el.querySelector(".pi-line-remark").value.trim() };
              var lid = el.getAttribute("data-line-id");
              if (lid) lineObj.lineId = lid;
              var req = el.getAttribute("data-req-detail");
              if (req) lineObj.requirementDetailId = req;
              var uom = el.getAttribute("data-uom");
              if (uom) lineObj.baseUomId = uom;
              payloadLines.push(lineObj);
            }
            if (payloadLines.length === 0) { errEl.textContent = t("wm4LoadWoFirst"); return; }
            var payload = {
              warehouseId: whId,
              issueDate: h.body.querySelector("#pi2-date").value,
              issuerName: h.body.querySelector("#pi2-issuer").value.trim(),
              remark: h.body.querySelector("#pi2-remark").value.trim(),
              lines: payloadLines,
            };
            var woVal = h.body.querySelector("#pi2-wo").value.trim();
            if (woVal) payload.woId = woVal;
            if (isEdit) payload.issueId = detail.issue_id;
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/wm/productionissue", payload);
              else await api("POST", "/api/v1/erp/wm/productionissue", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    var loadBtn = modal.body.querySelector("#pi2-load-wo");
    if (loadBtn) loadBtn.addEventListener("click", async function () {
      var errEl = modal.body.querySelector("#pi2-error"); errEl.textContent = "";
      var woId = modal.body.querySelector("#pi2-wo").value.trim();
      if (!woId) { errEl.textContent = t("billRequired"); return; }
      loadBtn.disabled = true;
      try {
        var res = await api("GET", "/api/v1/erp/wm/productionissue/workOrderLines/" + encodeURIComponent(woId));
        var fetched = res.data || [];
        var wrap = modal.body.querySelector("#pi2-lines");
        wrap.innerHTML = fetched.map(function (l) { return issueLineRowHtml(opts, l); }).join("");
        if (fetched.length === 0) errEl.textContent = t("noData");
      } catch (error) { errEl.textContent = error.message; } finally { loadBtn.disabled = false; }
    });
    var addBtn = modal.body.querySelector("#pi2-add-line");
    if (addBtn) addBtn.addEventListener("click", function () {
      var wrap = modal.body.querySelector("#pi2-lines");
      var tmp = document.createElement("div");
      tmp.innerHTML = issueLineRowHtml(opts, {});
      wrap.appendChild(tmp.firstChild);
    });
    modal.body.addEventListener("click", function (e) {
      if (e.target && e.target.classList && e.target.classList.contains("pi-line-remove")) {
        var rowEl = e.target.closest(".pi-line");
        if (rowEl) rowEl.parentNode.removeChild(rowEl);
      }
    });
  }
  root.registerPage("erp/wm_production_issue/index", renderProdIssues);

  // ==================== 2. 生产入库 /wm/production-receipt ====================
  var prState = { page: 1, keyword: "", status: "" };

  async function renderProdRecpts(container) {
    var opts = await fetchOptions();
    var q = "?page=" + prState.page + "&pageSize=10&keyword=" + encodeURIComponent(prState.keyword) + (prState.status ? "&status=" + encodeURIComponent(prState.status) : "");
    var body = await api("GET", "/api/v1/erp/wm/productionrecpt/list" + q);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && prState.page > 1) { prState.page = 1; return renderProdRecpts(container); }
    var reload = function () { return renderProdRecpts(container); };
    var rows = items.map(function (r) {
      var st = String(r.status || "");
      var id = esc(String(r.recpt_id));
      var actions = '<button type="button" class="btn-link" data-act="detail" data-id="' + id + '">' + esc(t("view")) + "</button>";
      if (st === "DRAFT" && can("wm:productionrecpt:edit")) {
        actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + id + '">' + esc(t("edit")) + "</button>";
        actions += '<button type="button" class="btn-link" data-act="execute" data-id="' + id + '">' + esc(t("wm4ExecuteRecpt")) + "</button>";
        actions += '<button type="button" class="btn-link" data-act="ordinary" data-id="' + id + '">' + esc(t("wm4OrdinaryRecpt")) + "</button>";
      }
      if (st === "DRAFT" && can("wm:productionrecpt:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + id + '">' + esc(t("delete")) + "</button>";
      return "<tr>" +
        '<td class="mono">' + esc(r.recpt_code || "—") + "</td>" +
        "<td>" + esc(r.wo_no || "—") + "</td>" +
        "<td>" + esc((r.material_code || "") + " " + (r.material_name || "")) + "</td>" +
        '<td class="num">' + esc(formatQty(r.quantity || 0)) + "</td>" +
        "<td>" + esc((r.warehouse_name || "—") + " / " + (r.location_name || "—")) + "</td>" +
        '<td class="mono">' + esc(r.recpt_date ? String(r.recpt_date).slice(0, 10) : "—") + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        '<td class="mono">' + esc(r.batch_code || "—") + "</td>" +
        '<td class="actions-cell">' + actions + "</td></tr>";
    }).join("");
    var head = "";
    if (can("wm:productionrecpt:add")) head += '<button type="button" class="btn btn--primary" id="pr-new-btn">' + esc(t("wm4NewRecpt")) + "</button>";
    if (can("wm:productionrecpt:export")) head += '<button type="button" class="btn" id="pr-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wm4RecptTitle"), t("wm4RecptDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="pr-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(prState.keyword) + '">' +
      '<select class="select" id="pr-status-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") }, { value: "DRAFT", label: "DRAFT" }, { value: "EXECUTED", label: "EXECUTED" },
      ], prState.status) + "</select>" +
      '<button type="button" class="btn" id="pr-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="pr-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + "</th><th>" + esc(t("wm4WoId")) + "</th><th>" + esc(t("colMaterial")) + "</th><th>" +
      esc(t("colQuantity")) + "</th><th>" + esc(t("colLocation")) + "</th><th>" + esc(t("wm3ReceiveDate")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" +
      esc(t("wm4BatchCode")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("pr", prState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#pr-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openRecptEditor(opts, null, reload); });
    var expBtn = container.querySelector("#pr-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/productionrecpt/export?keyword=" + encodeURIComponent(prState.keyword) + (prState.status ? "&status=" + encodeURIComponent(prState.status) : ""), "production-receipts.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#pr-status-filter").addEventListener("change", function (e) { prState.status = e.target.value; prState.page = 1; reload(); });
    bindSearch(container, "pr", prState, reload, function (s) { s.status = ""; });
    bindPager(container, "pr", prState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.recpt_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        try {
          if (act === "detail") { openRecptDetail(id); return; }
          if (act === "edit") { openRecptEditor(opts, byId[id], reload); return; }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/productionrecpt/" + encodeURIComponent(id));
            root.toast(t("deletedOk"), "success");
            await reload();
            return;
          }
          if (act === "execute") {
            await api("PUT", "/api/v1/erp/wm/productionrecpt/execute/" + encodeURIComponent(id));
            root.toast(t("wm4RecptDone"), "success");
            await reload();
            return;
          }
          if (act === "ordinary") {
            await api("PUT", "/api/v1/erp/wm/productionrecpt-ordinary/execute/" + encodeURIComponent(id), {});
            root.toast(t("wm4RecptDone"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openRecptDetail(id) {
    var res = await api("GET", "/api/v1/erp/wm/productionrecpt/" + encodeURIComponent(id));
    var d = res.data || {};
    root.openModal({
      title: t("wm4RecptDetail") + " · " + (d.recpt_code || ""),
      body: '<div class="detail-grid">' +
        detailItem(t("colCode"), esc(d.recpt_code || "—")) +
        detailItem(t("colStatus"), statusTag(d.status)) +
        detailItem(t("wm4WoId"), esc((d.wo_no || "—") + " / " + (d.wo_id || "—"))) +
        detailItem(t("colMaterial"), esc((d.material_code || "") + " " + (d.material_name || ""))) +
        detailItem(t("wm3QtyReceived"), esc(formatQty(d.quantity || 0))) +
        detailItem(t("colWarehouse"), esc((d.warehouse_code || "") + " " + (d.warehouse_name || ""))) +
        detailItem(t("colLocation"), esc((d.location_code || "") + " " + (d.location_name || ""))) +
        detailItem(t("wm3ReceiveDate"), esc(d.recpt_date ? String(d.recpt_date).slice(0, 10) : "—")) +
        detailItem(t("colBatchCode"), '<span class="mono">' + esc(d.batch_code || "—") + "</span>") +
        detailItem(t("colRemark"), esc(d.remark || "—")) + "</div>",
      footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
    });
  }

  async function openRecptEditor(opts, row, onDone) {
    var isEdit = !!row;
    var detail = row || {};
    if (isEdit) {
      try { detail = (await api("GET", "/api/v1/erp/wm/productionrecpt/" + encodeURIComponent(String(row.recpt_id)))).data || row; } catch (e) { detail = row; }
    }
    var locations = await loadLocationsByWarehouse(detail.warehouse_id || (opts.warehouses && opts.warehouses[0] ? opts.warehouses[0].warehouse_id : ""));
    var modal = root.openModal({
      title: isEdit ? t("wm4EditRecpt") : t("wm4NewRecpt"),
      body: '<div class="form-grid">' +
        fieldHtml(t("wm4WoId"), '<input class="input input--num" id="pr2-wo" inputmode="numeric" value="' + esc(detail.wo_id || "") + '"' + (isEdit ? " disabled" : "") + ">", { required: true }) +
        fieldHtml(t("wm3QtyReceived"), '<input class="input input--num" id="pr2-qty" inputmode="decimal" value="' + esc(detail.quantity !== undefined && detail.quantity !== null ? formatQty(detail.quantity) : "") + '">', { required: true }) +
        fieldHtml(t("colWarehouse"), selectHtml("pr2-wh", whOptions(opts, false), detail.warehouse_id || ""), { required: true }) +
        fieldHtml(t("colLocation"), selectHtml("pr2-loc", locations, detail.location_id || (locations[0] ? locations[0].value : "")), { required: true }) +
        fieldHtml(t("wm3ReceiveDate"), '<input class="input" type="date" id="pr2-date" value="' + esc(detail.recpt_date ? String(detail.recpt_date).slice(0, 10) : todayStr()) + '">') +
        fieldHtml(t("colRemark"), '<input class="input" id="pr2-remark" value="' + esc(detail.remark || "") + '">', { full: true }) +
        '</div><p class="modal-error" id="pr2-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "pr2-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#pr2-error"); errEl.textContent = "";
            var payload = {
              woId: h.body.querySelector("#pr2-wo").value.trim(),
              quantity: h.body.querySelector("#pr2-qty").value.trim(),
              warehouseId: h.body.querySelector("#pr2-wh").value,
              locationId: h.body.querySelector("#pr2-loc").value,
              recptDate: h.body.querySelector("#pr2-date").value,
              remark: h.body.querySelector("#pr2-remark").value.trim(),
            };
            if (!payload.woId || !payload.quantity || !payload.warehouseId || !payload.locationId) { errEl.textContent = t("billRequired"); return; }
            if (isEdit) payload.recptId = detail.recpt_id;
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/wm/productionrecpt", payload);
              else await api("POST", "/api/v1/erp/wm/productionrecpt", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    modal.body.querySelector("#pr2-wh").addEventListener("change", async function (e) {
      var locSel = modal.body.querySelector("#pr2-loc");
      locSel.innerHTML = '<option value="">...</option>';
      var list = await loadLocationsByWarehouse(e.target.value);
      locSel.innerHTML = optionsHtml(list, list[0] ? list[0].value : "");
    });
  }
  root.registerPage("erp/wm_production_recpt/index", renderProdRecpts);

  // ==================== 3. 批次台账 /wm/batch-ledger ====================
  var btState = { page: 1, keyword: "", status: "" };

  async function renderBatchLedger(container) {
    var opts = await fetchOptions();
    var q = "?page=" + btState.page + "&pageSize=10&keyword=" + encodeURIComponent(btState.keyword) + (btState.status ? "&status=" + encodeURIComponent(btState.status) : "");
    var body = await api("GET", "/api/v1/erp/wm/batch/list" + q);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && btState.page > 1) { btState.page = 1; return renderBatchLedger(container); }
    var reload = function () { return renderBatchLedger(container); };
    var rows = items.map(function (b) {
      var id = esc(String(b.batch_id));
      var actions = '<button type="button" class="btn-link" data-act="detail" data-id="' + id + '">' + esc(t("view")) + "</button>" +
        '<button type="button" class="btn-link" data-act="label" data-id="' + id + '">' + esc(t("wm4BatchLabel")) + "</button>" +
        '<button type="button" class="btn-link" data-act="status" data-id="' + id + '">' + esc(t("wm4BatchStatus")) + "</button>";
      return "<tr>" +
        '<td class="mono">' + esc(b.batch_code || "—") + "</td>" +
        "<td>" + esc((b.material_code || "") + " " + (b.material_name || "")) + "</td>" +
        "<td>" + esc(b.vendor_batch_code || "—") + "</td>" +
        "<td>" + esc(b.warehouse_name || "—") + "</td>" +
        '<td class="mono">' + esc(b.production_date ? String(b.production_date).slice(0, 10) : "—") + "</td>" +
        '<td class="mono">' + esc(b.expiry_date ? String(b.expiry_date).slice(0, 10) : "—") + "</td>" +
        '<td class="num">' + esc(formatQty(b.quantity || 0)) + "</td>" +
        '<td class="num">' + esc(formatQty(b.received_qty || 0)) + "</td>" +
        '<td class="num">' + esc(formatQty(b.issued_qty || 0)) + "</td>" +
        "<td>" + statusTag(b.status) + "</td>" +
        '<td class="actions-cell">' + actions + "</td></tr>";
    }).join("");
    var head = "";
    if (can("wm:batch:add")) head += '<button type="button" class="btn btn--primary" id="bt-new-btn">' + esc(t("wm4NewBatch")) + "</button>";
    if (can("wm:batch:edit")) head += '<button type="button" class="btn" id="bt-expire-btn">' + esc(t("wm4CheckExpiry")) + "</button>";
    if (can("wm:batch:export")) head += '<button type="button" class="btn" id="bt-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wm4BatchTitle"), t("wm4BatchDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="bt-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(btState.keyword) + '">' +
      '<select class="select" id="bt-status-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") }, { value: "ACTIVE", label: "ACTIVE" }, { value: "LOCKED", label: "LOCKED" },
        { value: "EXPIRED", label: "EXPIRED" }, { value: "INACTIVE", label: "INACTIVE" }, { value: "CLOSED", label: "CLOSED" },
      ], btState.status) + "</select>" +
      '<button type="button" class="btn" id="bt-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="bt-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + "</th><th>" + esc(t("colMaterial")) + "</th><th>" + esc(t("wm4VendorBatch")) + "</th><th>" +
      esc(t("colWarehouse")) + "</th><th>" + esc(t("wm4ProdDate")) + "</th><th>" + esc(t("wm4ExpiryDate")) + "</th><th>" + esc(t("wm4BatchQty")) + "</th><th>" +
      esc(t("wm4ReceivedQty")) + "</th><th>" + esc(t("wm4IssuedQty")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="11" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("bt", btState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#bt-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openBatchEditor(opts, reload); });
    var expBtn = container.querySelector("#bt-expire-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try {
        var res = await api("POST", "/api/v1/erp/wm/batch/checkExpiry", {});
        root.toast(t("wm4ExpiredDone", { n: (res.data || {}).expired || 0 }), "success");
        await reload();
      } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    var expXlsx = container.querySelector("#bt-export-btn");
    if (expXlsx) expXlsx.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/batch/export?keyword=" + encodeURIComponent(btState.keyword) + (btState.status ? "&status=" + encodeURIComponent(btState.status) : ""), "batches.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#bt-status-filter").addEventListener("change", function (e) { btState.status = e.target.value; btState.page = 1; reload(); });
    bindSearch(container, "bt", btState, reload, function (s) { s.status = ""; });
    bindPager(container, "bt", btState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.batch_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = byId[id] || {};
        try {
          if (act === "detail") {
            root.openModal({
              title: t("wm4BatchDetail") + " · " + (row.batch_code || ""),
              body: '<div class="detail-grid">' +
                detailItem(t("colCode"), '<span class="mono">' + esc(row.batch_code || "—") + "</span>") +
                detailItem(t("colStatus"), statusTag(row.status)) +
                detailItem(t("colMaterial"), esc((row.material_code || "") + " " + (row.material_name || ""))) +
                detailItem(t("wm4MaterialSpec"), esc(row.material_spec || "—")) +
                detailItem(t("wm4VendorBatch"), esc(row.vendor_batch_code || "—")) +
                detailItem(t("wm3Vendor"), esc(row.vendor_name || "—")) +
                detailItem(t("colWarehouse"), esc((row.warehouse_code || "") + " " + (row.warehouse_name || ""))) +
                detailItem(t("wm4BatchQty"), esc(formatQty(row.quantity || 0))) +
                detailItem(t("wm4ReceivedQty"), esc(formatQty(row.received_qty || 0))) +
                detailItem(t("wm4IssuedQty"), esc(formatQty(row.issued_qty || 0))) +
                detailItem(t("wm4ProdDate"), esc(row.production_date ? String(row.production_date).slice(0, 10) : "—")) +
                detailItem(t("wm4ExpiryDate"), esc(row.expiry_date ? String(row.expiry_date).slice(0, 30) : "—")) +
                detailItem(t("wm4SourceDoc"), '<span class="mono">' + esc((row.source_doc_type || "—") + " / " + (row.source_doc_no || "—")) + "</span>") +
                detailItem(t("colRemark"), esc(row.remark || "—")) + "</div>",
              footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
            });
            return;
          }
          if (act === "label") {
            var res = await api("GET", "/api/v1/erp/wm/batch/" + encodeURIComponent(id) + "/label?layout=QR");
            var lb = res.data || {};
            root.openModal({
              title: t("wm4BatchLabel"),
              body: '<div class="detail-grid">' +
                detailItem(t("wm4SnList"), '<span class="mono">' + esc(lb.code || "—") + "</span>") +
                detailItem("Layout", esc(lb.layout || "QR")) +
                detailItem(t("colMaterial"), esc((lb.materialCode || "") + " " + (lb.materialName || ""))) +
                detailItem(t("wm4SnList"), '<span class="mono">' + esc(((lb.symbols || [{}])[0] || {}).value || "—") + "</span>") +
                "</div>",
              footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
            });
            return;
          }
          if (act === "status") {
            root.openModal({
              title: t("wm4SelectBatchStatus"),
              body: '<div class="form-grid">' + fieldHtml(t("colStatus"), '<select class="select" id="bt2-status">' + optionsHtml([
                { value: "ACTIVE", label: "ACTIVE" }, { value: "LOCKED", label: "LOCKED" }, { value: "EXPIRED", label: "EXPIRED" },
                { value: "INACTIVE", label: "INACTIVE" }, { value: "CLOSED", label: "CLOSED" },
              ], row.status || "ACTIVE") + "</select>") + '</div><p class="modal-error" id="bt2-error"></p>',
              footer: [
                { label: t("cancel"), onClick: function (h) { h.close(); } },
                {
                  label: t("save"), kind: "primary", id: "bt2-save",
                  onClick: async function (h, btn) {
                    var target = h.body.querySelector("#bt2-status").value;
                    btn.disabled = true;
                    try {
                      await api("PUT", "/api/v1/erp/wm/batch/changeStatus?batchId=" + encodeURIComponent(id) + "&status=" + encodeURIComponent(target));
                      root.toast(t("wm4BatchStatusDone"), "success");
                      h.close();
                      await reload();
                    } catch (error) { h.body.querySelector("#bt2-error").textContent = error.message; } finally { btn.disabled = false; }
                  },
                },
              ],
            });
            return;
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  function openBatchEditor(opts, onDone) {
    var cmdId = "UI21-" + Date.now() + "-" + Math.floor(Math.random() * 900 + 100);
    var modal = root.openModal({
      title: t("wm4NewBatch"),
      body: '<div class="form-grid">' +
        fieldHtml(t("colMaterial"), selectHtml("bt2-material", materialOptions(opts, false), ""), { required: true }) +
        fieldHtml(t("colWarehouse"), selectHtml("bt2-wh", whOptions(opts, false), ""), { required: true }) +
        fieldHtml(t("wm4VendorBatch"), '<input class="input" id="bt2-vbatch" placeholder="' + esc(t("wm4VendorBatch")) + '">') +
        fieldHtml(t("wm4BatchQty"), '<input class="input input--num" id="bt2-qty" inputmode="decimal" value="10">', { required: true }) +
        fieldHtml(t("wm4ProdDate"), '<input class="input" type="date" id="bt2-pdate" value="' + todayStr() + '">') +
        fieldHtml(t("wm4ExpiryDate"), '<input class="input" type="date" id="bt2-edate">') +
        fieldHtml(t("colRemark"), '<input class="input" id="bt2-remark">', { full: true }) +
        '</div><p class="modal-error" id="bt2-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "bt2-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#bt2-error"); errEl.textContent = "";
            var payload = {
              commandId: cmdId,
              materialId: h.body.querySelector("#bt2-material").value,
              warehouseId: h.body.querySelector("#bt2-wh").value,
              quantity: h.body.querySelector("#bt2-qty").value.trim(),
              vendorBatchCode: h.body.querySelector("#bt2-vbatch").value.trim(),
              productionDate: h.body.querySelector("#bt2-pdate").value,
              expiryDate: h.body.querySelector("#bt2-edate").value,
              remark: h.body.querySelector("#bt2-remark").value.trim(),
              status: "ACTIVE",
            };
            if (!payload.materialId || !payload.warehouseId || !payload.quantity) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/batch/createBatch", payload);
              root.toast(t("wm4BatchCreated"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    return modal;
  }
  root.registerPage("erp/wm_batch/index", renderBatchLedger);
})();
