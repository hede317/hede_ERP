(function () {
  "use strict";

  // Day 17 / Batch B-2：erp/wm 仓储第二批页面
  // 盘点计划 / 库存对账 / 库存估值 / 退料管理 / 上料交接 / 追溯审计
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var can = function (perm) { return root.can ? root.can(perm) : true; };

  var WM2_TEXTS = {
    wm2StocktakingTitle: ["盘点计划", "Stocktaking Plans", "Planos de Inventário", "Plans d'inventaire", "انوینٹری منصوبہ", "ইনভেন্টরি পরিকল্পনা"],
    wm2StocktakingDesc: ["创建盘点计划、生成账面快照并录入实盘；支持盲盘掩码、差异过账、流程提交与冲突复盘。", "Create plans, snapshot book quantities and enter counts; supports blind masking, adjustment posting, flow submit and conflict recount.", "Crie planos, gere instantâneos e registre contagens; suporta contagem cega, lançamento e recontagem.", "Créez des plans, figez les quantités comptables et saisissez les comptages ; prise en charge du comptage à l'aveugle, validation et recomptage.", "منصوبے بنائیں، کتابی مقدار محفوظ کریں اور گنتی درج کریں؛ بلائنڈ گنتی، پوسٹنگ اور دوبارہ گنتی شامل ہے۔", "পরিকল্পনা তৈরি, হিসাবি পরিমাণ স্ন্যাপশট ও গণনা এন্ট্রি; ব্লাইন্ড গণনা, পোস্টিং ও পুনর্গণনা সমর্থিত।"],
    wm2ReconTitle: ["库存对账", "Stock Reconciliation", "Conciliação de Estoque", "Rapprochement de stock", "اسٹاک مصالحت", "স্টক পুনর্মিলন"],
    wm2ReconDesc: ["按库存维度汇总账面数量与流水净额并记录差异，支持全量/按物料校验与最近一次运行结果。", "Aggregate book quantities vs ledger net by stock dimension, record differences, and support full/per-material runs.", "Consolide quantidade contábil vs saldo líquido do razão por dimensão e registre diferenças.", "Compare quantités comptables et solde net du grand livre par dimension et enregistrez les écarts.", "کتابی مقدار اور لیجر خالص کا موازنہ کر کے فرق درج کریں؛ مکمل یا مٹیریل وائز چیک ممکن ہے۔", "হিসাবি পরিমাণ ও লেজার নিট তুলনা করে পার্থক্য নথিভুক্ত করুন; সম্পূর্ণ বা উপাদানভিত্তিক যাচাই সম্ভব।"],
    wm2ValuationTitle: ["库存估值", "Inventory Valuation", "Avaliação de Estoque", "Valorisation du stock", "اسٹاک تشخیص", "স্টক মূল্যায়ন"],
    wm2ValuationDesc: ["按库存行展示数量、单位成本与库存金额，可按仓库、分类与关键字筛选并导出。", "View quantity, unit cost and stock value per stock row, filter by warehouse, category and keyword, and export.", "Veja quantidade, custo unitário e valor por linha de estoque, filtre e exporte.", "Consultez quantité, coût unitaire et valeur par ligne de stock, filtrez et exportez.", "ہر اسٹاک لائن کی مقدار، یونٹ لاگت اور مالیت دیکھیں، فلٹر اور ایکسپورٹ کریں۔", "প্রতি স্টক লাইনের পরিমাণ, একক খরচ ও মূল্য দেখুন, ফিল্টার ও রপ্তানি করুন।"],
    wm2ReturnTitle: ["退料管理", "Material Returns", "Devoluções de Material", "Retours de matériaux", "مٹیریل واپسی", "উপাদান ফেরত"],
    wm2ReturnDesc: ["按真实生产发料事实创建退料草稿（良品/不良/报废），并支持不良退料行的质量放行。", "Create return drafts from real production issue facts (good/defect/scrap) and release defect lines after quality review.", "Crie rascunhos de devolução a partir de saídas de produção reais e libere linhas defeituosas.", "Créez des brouillons de retour à partir des sorties de production réelles et libérez les lignes défectueuses.", "اصل پیداواری اجراء سے واپسی مسودہ بنائیں (اچھا/خراب/اسقاط) اور خراب لائنوں کی کوالٹی رہائی کریں۔", "প্রকৃত উৎপাদন ইস্যু থেকে ফেরত খসড়া তৈরি করুন (ভালো/ত্রুটিপূর্ণ/স্ক্র্যাপ) ও ত্রুটিপূর্ণ লাইন মুক্তি দিন।"],
    wm2HandoverTitle: ["上料交接", "Material Handover", "Handover de Material", "Remise de matériaux", "مٹیریل حوالگی", "উপাদান হস্তান্তর"],
    wm2HandoverDesc: ["维护工单上料交接草稿与库位流转记录，校验源/目标库位与仓库有效性。", "Maintain work-order material handover drafts and location transfers with warehouse/location validation.", "Mantenha rascunhos de handover e transferências de local com validação.", "Gérez les brouillons de remise et transferts d'emplacement avec validation.", "ورک آرڈر مٹیریل حوالگی مسودے اور لوکیشن منتقلی درج کریں، لوکیشن و گودام کی تصدیق کے ساتھ۔", "ওয়ার্ক-অর্ডার উপাদান হস্তান্তর খসড়া ও লোকেশন স্থানান্তর রাখুন, যাচাইসহ।"],
    wm2TraceTitle: ["追溯审计", "Trace Audit", "Auditoria de Rastreabilidade", "Audit de traçabilité", "ٹریس آڈٹ", "ট্রেস অডিট"],
    wm2TraceDesc: ["按物料生成只读 ERP 追溯快照审计（缺失序列号/批次、投影不一致、预留不守恒等）并查看历史报告摘要。", "Generate read-only ERP trace snapshot audits by material and review historical report digests.", "Gere auditorias somente leitura por material e consulte resumos históricos.", "Générez des audits en lecture seule par matériau et consultez les résumés historiques.", "مٹیریل کے حساب سے صرف پڑھنے والا ٹریس آڈٹ بنائیں اور سابقہ رپورٹس دیکھیں۔", "উপাদান অনুযায়ী রিড-ওনলি ট্রেস অডিট তৈরি করুন ও পূর্ববর্তী রিপোর্ট দেখুন।"],
    wm2NewPlan: ["新增盘点计划", "New plan", "Novo plano", "Nouveau plan", "نیا منصوبہ", "নতুন পরিকল্পনা"],
    wm2PlanDetail: ["盘点明细与录入", "Count lines", "Linhas de contagem", "Lignes de comptage", "گنتی کی تفصیل", "গণনা লাইন"],
    wm2GenerateLines: ["生成账面明细", "Generate lines", "Gerar linhas", "Générer les lignes", "لائنیں بنائیں", "লাইন তৈরি"],
    wm2PostAdjust: ["差异过账", "Post adjustment", "Lançar ajuste", "Valider l'ajustement", "ایڈجسٹمنٹ پوسٹ", "সমন্বয় পোস্ট"],
    wm2SubmitApproval: ["提交审批", "Submit", "Enviar", "Soumettre", "جمع کرائیں", "জমা"],
    wm2Recount: ["复盘", "Recount", "Recontar", "Recompter", "دوبارہ گنتی", "পুনর্গণনা"],
    wm2RecountLine: ["复盘此行", "Recount line", "Recontar linha", "Recompter ligne", "اس لائن کی دوبارہ گنتی", "এই লাইন পুনর্গণনা"],
    wm2SaveCounts: ["保存实盘数", "Save counts", "Salvar contagens", "Enregistrer comptages", "گنتی محفوظ کریں", "গণনা সংরক্ষণ"],
    wm2MaskedHint: ["盲盘模式：在提交审批前隐藏账面数量与实盘数量。", "Blind mode: book and actual quantities are hidden until submission.", "Modo cego: quantidades ocultas até o envio.", "Mode aveugle : quantités masquées jusqu'à soumission.", "بلائنڈ موڈ: جمع کرانے تک مقدار چھپی رہے گی۔", "ব্লাইন্ড মোড: জমা না দেওয়া পর্যন্ত পরিমাণ লুকানো থাকে।"],
    wm2CountMode: ["盘点模式", "Count mode", "Modo de contagem", "Mode de comptage", "گنتی موڈ", "গণনা মোড"],
    wm2CountModeOpen: ["明盘", "Open", "Aberto", "Ouvert", "اوپن", "ওপেন"],
    wm2CountModeBlind: ["盲盘", "Blind", "Cego", "Aveugle", "بلائنڈ", "ব্লাইন্ড"],
    wm2LineCount: ["行数", "Lines", "Linhas", "Lignes", "لائنیں", "লাইন"],
    wm2Counted: ["已录/总行", "Counted/Lines", "Contadas/Linhas", "Comptées/Lignes", "گنتی/کل", "গণনা/লাইন"],
    wm2BookQty: ["账面数量", "Book qty", "Qtd. contábil", "Qté comptable", "کتابی مقدار", "হিসাবি পরিমাণ"],
    wm2ActualQty: ["实盘数量", "Actual qty", "Qtd. real", "Qté réelle", "اصل مقدار", "প্রকৃত পরিমাণ"],
    wm2DiffQty: ["差异数量", "Difference", "Diferença", "Écart", "فرق", "পার্থক্য"],
    wm2RunReconcile: ["执行全量校验", "Run full check", "Executar verificação", "Lancer le contrôle", "مکمل جانچ چلائیں", "সম্পূর্ণ যাচাই চালান"],
    wm2LatestRun: ["最近一次校验", "Latest run", "Última execução", "Dernière exécution", "آخری جانچ", "সর্বশেষ যাচাই"],
    wm2TxBalance: ["流水净额", "Ledger balance", "Saldo do razão", "Solde grand livre", "لیجر خالص", "লেজার নিট"],
    wm2ReconcileDone: ["校验完成：{code}，差异维度 {n}", "Check done: {code}, {n} differences", "Verificação concluída: {code}, {n} diferenças", "Contrôle terminé : {code}, {n} écarts", "جانچ مکمل: {code}، {n} فرق", "যাচাই সম্পন্ন: {code}, {n} পার্থক্য"],
    wm2ValuationDetail: ["估值明细", "Valuation detail", "Detalhe da avaliação", "Détail de valorisation", "تشخیص تفصیل", "মূল্যায়ন বিবরণ"],
    wm2UnitCost: ["单位成本", "Unit cost", "Custo unitário", "Coût unitaire", "یونٹ لاگت", "একক খরচ"],
    wm2TotalCost: ["库存金额", "Stock value", "Valor do estoque", "Valeur du stock", "اسٹاک مالیت", "স্টক মূল্য"],
    wm2NewReturn: ["新增退料单", "New return", "Nova devolução", "Nouveau retour", "نئی واپسی", "নতুন ফেরত"],
    wm2SourceTx: ["原发料流水", "Issue transaction", "Transação de saída", "Transaction de sortie", "اصل اجراء ٹرانزیکشن", "মূল ইস্যু লেনদেন"],
    wm2ReturnType: ["退料类型", "Return type", "Tipo de devolução", "Type de retour", "واپسی قسم", "ফেরত প্রকার"],
    wm2ReturnGood: ["良品退料", "Good", "Bom", "Bon", "اچھا", "ভালো"],
    wm2ReturnDefect: ["不良退料", "Defect", "Defeituoso", "Défectueux", "خراب", "ত্রুটিপূর্ণ"],
    wm2ReturnScrap: ["报废退料", "Scrap", "Sucata", "Rebut", "اسقاط", "স্ক্র্যাপ"],
    wm2QualityStatus: ["质量状态", "Quality status", "Status de qualidade", "Statut qualité", "کوالٹی حالت", "গুণমান অবস্থা"],
    wm2QualityRelease: ["质量放行", "Quality release", "Liberação de qualidade", "Libération qualité", "کوالٹی رہائی", "গুণমান মুক্তি"],
    wm2ReleaseReason: ["放行原因", "Release reason", "Motivo da liberação", "Motif de libération", "رہائی کی وجہ", "মুক্তির কারণ"],
    wm2NoSources: ["当前仓库没有可退的原发料流水", "No returnable issue transactions in this warehouse", "Sem transações de saída devolvíveis", "Aucune sortie retournable", "اس گودام میں کوئی قابل واپسی اجراء نہیں", "এই গুদামে ফেরতযোগ্য ইস্যু নেই"],
    wm2ReturnDetail: ["退料明细", "Return detail", "Detalhe da devolução", "Détail du retour", "واپسی تفصیل", "ফেরত বিবরণ"],
    wm2NewHandover: ["新增交接单", "New handover", "Novo handover", "Nouvelle remise", "نئی حوالگی", "নতুন হস্তান্তর"],
    wm2FromLocation: ["源库位", "From location", "Local origem", "Emplacement source", "ماخذ لوکیشن", "উৎস লোকেশন"],
    wm2ToLocation: ["目标库位", "To location", "Local destino", "Emplacement cible", "ہدف لوکیشن", "লক্ষ্য লোকেশন"],
    wm2HandoverDetail: ["交接明细", "Handover detail", "Detalhe do handover", "Détail de la remise", "حوالگی تفصیل", "হস্তান্তর বিবরণ"],
    wm2RunAudit: ["发起审计", "Run audit", "Executar auditoria", "Lancer l'audit", "آڈٹ چلائیں", "অডিট চালান"],
    wm2AuditAll: ["全部物料", "All materials", "Todos os materiais", "Tous les matériaux", "تمام مٹیریل", "সব উপাদান"],
    wm2AuditReport: ["审计报告", "Audit report", "Relatório de auditoria", "Rapport d'audit", "آڈٹ رپورٹ", "অডিট রিপোর্ট"],
    wm2AuditFindings: ["差异项", "Findings", "Achados", "Constats", "اختلافات", "পার্থক্য"],
    wm2AuditTotals: ["库存汇总维度", "Stock totals", "Totais de estoque", "Totaux de stock", "اسٹاک خلاصے", "স্টক মোট"],
    wm2AuditGaps: ["未纳入范围", "Not covered", "Não coberto", "Non couvert", "غیر شامل", "অন্তর্ভুক্ত নয়"],
    wm2AuditDone: ["审计已生成：{id}", "Audit created: {id}", "Auditoria gerada: {id}", "Audit créé : {id}", "آڈٹ تیار: {id}", "অডিট তৈরি: {id}"],
    wm2ViewReport: ["查看报告", "View report", "Ver relatório", "Voir le rapport", "رپورٹ دیکھیں", "রিপোর্ট দেখুন"],
    wm2View: ["查看", "View", "Ver", "Voir", "دیکھیں", "দেখুন"],
    wm2AddRow: ["添加行", "Add row", "Adicionar linha", "Ajouter une ligne", "قطار شامل کریں", "সারি যোগ করুন"],
    wm2SelectWarehouse: ["请选择仓库", "Select warehouse", "Selecione o armazém", "Sélectionnez l'entrepôt", "گودام منتخب کریں", "গুদাম নির্বাচন করুন"],
    wm2SelectMaterial: ["请选择物料", "Select material", "Selecione o material", "Sélectionnez le matériau", "مٹیریل منتخب کریں", "উপাদান নির্বাচন করুন"],
    wm2SelectLocation: ["请选择库位", "Select location", "Selecione o local", "Sélectionnez l'emplacement", "لوکیشن منتخب کریں", "লোকেশন নির্বাচন করুন"],
    wm2OrderDate: ["盘点日期", "Planned date", "Data planejada", "Date prévue", "منصوبہ تاریخ", "পরিকল্পিত তারিখ"],
    wm2RunNo: ["运行号", "Run ID", "ID da execução", "ID d'exécution", "رن آئی ڈی", "রান আইডি"]
  };
  (function () {
    var codes = ["zh", "en", "pt", "fr", "ur", "bn"];
    var dict = { zh: {}, en: {}, pt: {}, fr: {}, ur: {}, bn: {} };
    Object.keys(WM2_TEXTS).forEach(function (key) {
      codes.forEach(function (code, idx) { dict[code][key] = WM2_TEXTS[key][idx]; });
    });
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
  function formatTime(value) { return value ? String(value).slice(0, 19).replace("T", " ") : "—"; }
  function todayStr() {
    var d = new Date();
    var pad = function (n) { return n < 10 ? "0" + n : String(n); };
    return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate());
  }
  function statusTag(status) {
    var text = status === null || status === undefined || status === "" ? "—" : String(status);
    var cls = "tag--info";
    if (/^(DRAFT|CLOSED|BALANCED|MATCH|REVIEW_REQUIRED|PENDING_RELEASE)$/.test(text)) cls = "tag--muted";
    else if (/^(POSTED|COMPLETED|APPROVED|RELEASED|BOUND)$/.test(text)) cls = "tag--ok";
    else if (/^(RECOUNT_REQUIRED|DIFF|RECOUNT_OPEN|PENDING)$/.test(text)) cls = "tag--danger";
    return '<span class="tag ' + cls + '">' + esc(text) + "</span>";
  }
  function whOptions(opts, includeEmpty, emptyLabel) {
    var list = (opts.warehouses || []).map(function (w) {
      return { value: String(w.warehouse_id), label: (w.warehouse_code || "") + " " + (w.warehouse_name || "") };
    });
    if (includeEmpty) list.unshift({ value: "", label: emptyLabel || t("wmAllWarehouses") });
    return list;
  }
  function materialOptions(opts, includeEmpty) {
    var list = (opts.materials || []).map(function (m) {
      return { value: String(m.material_id), label: (m.material_code || "") + " " + (m.material_name || "") };
    });
    if (includeEmpty) list.unshift({ value: "", label: "—" });
    return list;
  }
  function categoryOptions(opts, includeAll) {
    var list = (opts.categories || []).map(function (c) {
      return { value: String(c.category_id), label: (c.category_code || "") + " " + (c.category_name || "") };
    });
    if (includeAll) list.unshift({ value: "", label: t("wmAllCategories") });
    return list;
  }
  async function loadAreasByWarehouse(whId) {
    if (!whId) return [];
    var body = await api("GET", "/api/v1/erp/wm/storagearea/list-by-warehouse/" + encodeURIComponent(whId));
    return (body.data || []).map(function (a) { return { value: String(a.area_id), label: (a.area_code || "") + " " + (a.area_name || "") }; });
  }
  async function loadLocationsByWarehouse(whId) {
    if (!whId) return [];
    var areas = await loadAreasByWarehouse(whId);
    var out = [];
    for (var i = 0; i < areas.length; i++) {
      var body = await api("GET", "/api/v1/erp/wm/storagelocation/list-by-area/" + encodeURIComponent(areas[i].value));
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
  function enumSelect(id, pairs, selected) {
    return selectHtml(id, pairs.map(function (p) { return { value: p[0], label: p[1] }; }), selected);
  }

  // ==================== 1. 盘点计划 /wm/stocktaking ====================
  var spState = { page: 1, keyword: "", status: "" };

  async function renderStocktaking(container) {
    var opts = await fetchOptions();
    var query = "?page=" + spState.page + "&pageSize=10&keyword=" + encodeURIComponent(spState.keyword) + (spState.status ? "&status=" + encodeURIComponent(spState.status) : "");
    var body = await api("GET", "/api/v1/erp/wm/stocktaking/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && spState.page > 1) { spState.page = 1; return renderStocktaking(container); }
    var reload = function () { return renderStocktaking(container); };
    var rows = items.map(function (r) {
      var st = String(r.status || "");
      var id = esc(String(r.plan_id));
      var actions = '<button type="button" class="btn-link" data-act="detail" data-id="' + id + '">' + esc(t("wm2PlanDetail")) + "</button>";
      if ((st === "DRAFT" || st === "REJECTED") && can("wm:stocktaking:edit")) actions += '<button type="button" class="btn-link" data-act="generate" data-id="' + id + '">' + esc(t("wm2GenerateLines")) + "</button>";
      if (st === "DRAFT" && can("wm:stocktaking:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + id + '">' + esc(t("delete")) + "</button>";
      if (st === "GENERATED" && !r.select_flow_id && can("wm:stocktaking:edit")) actions += '<button type="button" class="btn-link" data-act="post" data-id="' + id + '">' + esc(t("wm2PostAdjust")) + "</button>";
      if (st === "GENERATED" && can("wm:stocktaking:edit")) actions += '<button type="button" class="btn-link" data-act="submit" data-id="' + id + '">' + esc(t("wm2SubmitApproval")) + "</button>";
      return "<tr>" +
        '<td class="mono">' + esc(r.plan_code || "—") + "</td>" +
        "<td>" + esc(r.plan_name || "—") + "</td>" +
        "<td>" + esc((r.warehouse_code || "") + " " + (r.warehouse_name || "")) + "</td>" +
        "<td>" + esc(r.area_name || "—") + "</td>" +
        '<td class="mono">' + esc(r.planned_date ? String(r.planned_date).slice(0, 10) : "—") + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        '<td class="num">' + esc((r.counted_count === null || r.counted_count === undefined ? 0 : r.counted_count) + " / " + (r.line_count === null || r.line_count === undefined ? 0 : r.line_count)) + "</td>" +
        "<td>" + esc(r.count_mode === "BLIND" ? t("wm2CountModeBlind") : t("wm2CountModeOpen")) + "</td>" +
        '<td class="actions-cell">' + actions + "</td></tr>";
    }).join("");
    var head = "";
    if (can("wm:stocktaking:add")) head += '<button type="button" class="btn btn--primary" id="sp-new-btn">' + esc(t("wm2NewPlan")) + "</button>";
    if (can("wm:stocktaking:export")) head += '<button type="button" class="btn" id="sp-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wm2StocktakingTitle"), t("wm2StocktakingDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="sp-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(spState.keyword) + '">' +
      '<select class="select" id="sp-status-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") }, { value: "DRAFT", label: "DRAFT" }, { value: "GENERATED", label: "GENERATED" },
        { value: "POSTED", label: "POSTED" }, { value: "COMPLETED", label: "COMPLETED" }, { value: "RECOUNT_REQUIRED", label: "RECOUNT_REQUIRED" },
      ], spState.status) + "</select>" +
      '<button type="button" class="btn" id="sp-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="sp-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colCode")) + "</th><th>" + esc(t("colName")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("wmArea")) + "</th>" +
      "<th>" + esc(t("wm2OrderDate")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("wm2Counted")) + "</th><th>" + esc(t("wm2CountMode")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("sp", spState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#sp-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openPlanEditor(opts, reload); });
    var expBtn = container.querySelector("#sp-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/stocktaking/export?keyword=" + encodeURIComponent(spState.keyword) + (spState.status ? "&status=" + encodeURIComponent(spState.status) : ""), "stocktaking.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#sp-status-filter").addEventListener("change", function (e) { spState.status = e.target.value; spState.page = 1; reload(); });
    bindSearch(container, "sp", spState, reload, function (s) { s.status = ""; });
    bindPager(container, "sp", spState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.plan_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = byId[id];
        try {
          if (act === "detail") { openPlanDetail(id, reload); return; }
          if (act === "generate") {
            var res = await api("PUT", "/api/v1/erp/wm/stocktaking/generateLines/" + encodeURIComponent(id), {});
            root.toast(t("savedOk"), "success");
            await reload();
            return;
          }
          if (act === "post") {
            await api("PUT", "/api/v1/erp/wm/stocktaking/postAdjustment/" + encodeURIComponent(id), {});
            root.toast(t("savedOk"), "success");
            await reload();
            return;
          }
          if (act === "submit") { openSubmitFlow(id, row, reload); return; }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/stocktaking/" + encodeURIComponent(id));
            root.toast(t("deletedOk"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openPlanEditor(opts, onDone) {
    var whs = whOptions(opts, false, "");
    root.openModal({
      title: t("wm2NewPlan"), size: "lg",
      body: '<div class="form-grid">' +
        fieldHtml(t("colName"), '<input class="input" id="sp2-name">', { required: true }) +
        fieldHtml(t("colWarehouse"), selectHtml("sp2-wh", whs, ""), { required: true }) +
        fieldHtml(t("wmArea"), selectHtml("sp2-area", [{ value: "", label: t("wmAllAreas") }], "")) +
        fieldHtml(t("wm2OrderDate"), '<input class="input" type="date" id="sp2-date" value="' + todayStr() + '">') +
        fieldHtml(t("wm2CountMode"), enumSelect("sp2-mode", [["OPEN", t("wm2CountModeOpen")], ["BLIND", t("wm2CountModeBlind")]], "OPEN")) +
        fieldHtml(t("wmFlowId"), '<input class="input input--num" id="sp2-flow" inputmode="numeric">') +
        fieldHtml(t("colRemark"), '<input class="input" id="sp2-remark">', { full: true }) +
        '</div><p class="modal-error" id="sp2-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "sp2-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#sp2-error"); errEl.textContent = "";
            var payload = {
              planName: h.body.querySelector("#sp2-name").value.trim(),
              warehouseId: h.body.querySelector("#sp2-wh").value,
              areaId: h.body.querySelector("#sp2-area").value || null,
              plannedDate: h.body.querySelector("#sp2-date").value,
              countMode: h.body.querySelector("#sp2-mode").value,
              selectFlowId: h.body.querySelector("#sp2-flow").value.trim() || null,
              remark: h.body.querySelector("#sp2-remark").value.trim(),
            };
            if (!payload.planName || !payload.warehouseId) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/stocktaking", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    var whSel = document.getElementById("sp2-wh");
    if (whSel) whSel.addEventListener("change", async function () {
      var areas = await loadAreasByWarehouse(whSel.value);
      var areaSel = document.getElementById("sp2-area");
      if (areaSel) areaSel.innerHTML = optionsHtml(areas, "");
    });
  }

  function openSubmitFlow(id, row, onDone) {
    root.openModal({
      title: t("wm2SubmitApproval"),
      body: '<div class="form-grid">' + fieldHtml(t("wmFlowId"), '<input class="input input--num" id="sp2s-flow" inputmode="numeric" value="' + esc(row && row.select_flow_id ? row.select_flow_id : 1) + '">', { required: true }) + '</div><p class="modal-error" id="sp2s-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("wm2SubmitApproval"), kind: "primary", id: "sp2s-run",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#sp2s-error"); errEl.textContent = "";
            var flow = h.body.querySelector("#sp2s-flow").value.trim();
            if (!flow) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/stocktaking/submit/" + encodeURIComponent(id), { selectFlowId: flow });
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  async function openPlanDetail(planId, onListDone) {
    var res = await api("GET", "/api/v1/erp/wm/stocktaking/" + encodeURIComponent(planId));
    var plan = res.data || {};
    var lines = plan.lines || [];
    var st = String(plan.status || "");
    var editablePlan = ["GENERATED", "RECOUNT_REQUIRED", "APPROVING"].indexOf(st) >= 0;
    var masked = plan.count_mode === "BLIND" && ["GENERATED", "APPROVING", "RECOUNT_REQUIRED", "RECOUNT_OPEN"].indexOf(st) >= 0;
    var canEdit = can("wm:stocktaking:edit");
    var canRecount = can("wm:stocktaking:recount");
    var rowsHtml = lines.map(function (l) {
      var lineStatus = String(l.status || "");
      var editableLine = false;
      if (editablePlan) {
        if (st === "GENERATED") editableLine = lineStatus === "PENDING";
        else editableLine = (lineStatus === "RECOUNT_REQUIRED" || lineStatus === "RECOUNT_OPEN") && Number(l.count_revision) > 0;
      }
      var actualVal = (masked || l.actual_quantity === null || l.actual_quantity === undefined) ? "" : formatQty(l.actual_quantity);
      var actualCell = (editableLine && canEdit)
        ? '<input class="input input--num sp-actual" style="max-width:100px" inputmode="decimal" data-line-id="' + esc(String(l.line_id)) + '" data-rev="' + esc(String(l.count_revision || 0)) + '" value="' + esc(actualVal) + '">'
        : esc(actualVal === "" ? "—" : actualVal);
      var recountBtn = "";
      if (canRecount && editablePlan && (lineStatus === "PENDING" || lineStatus === "RECOUNT_OPEN" || lineStatus === "RECOUNT_REQUIRED") && Number(l.stock_id)) {
        recountBtn = ' <button type="button" class="btn-link sp-recount-line" data-line-id="' + esc(String(l.line_id)) + '">' + esc(t("wm2RecountLine")) + "</button>";
      }
      return "<tr>" +
        '<td class="mono">' + esc(l.material_code || "—") + "</td>" +
        "<td>" + esc(l.material_name || "—") + "</td>" +
        '<td class="mono">' + esc(l.batch_code || "—") + "</td>" +
        '<td class="mono">' + esc(l.location_code || "—") + "</td>" +
        '<td class="num">' + esc(masked ? "***" : formatQty(l.book_quantity || 0)) + "</td>" +
        '<td class="num">' + actualCell + "</td>" +
        '<td class="num">' + esc(masked ? "***" : formatQty(l.difference_quantity || 0)) + "</td>" +
        "<td>" + statusTag(l.status) + "</td>" +
        '<td class="actions-cell">' + (recountBtn || "—") + "</td></tr>";
    }).join("");
    var footer = [{ label: t("close"), onClick: function (h) { h.close(); } }];
    if (editablePlan && canEdit) {
      footer.unshift({
        label: t("wm2SaveCounts"), kind: "primary", id: "sp2d-save",
        onClick: async function (h, btn) {
          var errEl = h.body.querySelector("#sp2d-error"); errEl.textContent = "";
          var inputs = h.body.querySelectorAll(".sp-actual");
          var payloadLines = [];
          var invalid = false;
          Array.prototype.forEach.call(inputs, function (inp) {
            var val = inp.value.trim();
            if (val === "") { invalid = true; return; }
            payloadLines.push({ lineId: inp.getAttribute("data-line-id"), actualQuantity: val, countRevision: Number(inp.getAttribute("data-rev") || 0) });
          });
          if (invalid || payloadLines.length === 0) { errEl.textContent = t("billRequired"); return; }
          btn.disabled = true;
          try {
            await api("PUT", "/api/v1/erp/wm/stocktaking", { planId: plan.plan_id, lines: payloadLines });
            root.toast(t("savedOk"), "success");
            h.close();
            if (onListDone) await onListDone();
            openPlanDetail(planId, onListDone);
          } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
        },
      });
    }
    var modal = root.openModal({
      title: t("wm2PlanDetail") + " · " + (plan.plan_code || ""), size: "lg",
      body: '<div class="detail-grid" style="margin-bottom:8px">' +
        '<div class="detail-item"><span class="detail-label">' + esc(t("colWarehouse")) + '</span><span class="detail-value">' + esc((plan.warehouse_code || "") + " " + (plan.warehouse_name || "")) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value">' + statusTag(plan.status) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wm2CountMode")) + '</span><span class="detail-value">' + esc(plan.count_mode === "BLIND" ? t("wm2CountModeBlind") : t("wm2CountModeOpen")) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wm2Counted")) + '</span><span class="detail-value">' + esc((plan.counted_count || 0) + " / " + (plan.line_count || 0)) + "</span></div>" +
        "</div>" + (masked ? '<p class="panel-note" style="margin-bottom:6px">' + esc(t("wm2MaskedHint")) + "</p>" : "") +
        '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colBatchCode")) + "</th><th>" + esc(t("colLocation")) +
        "</th><th>" + esc(t("wm2BookQty")) + "</th><th>" + esc(t("wm2ActualQty")) + "</th><th>" + esc(t("wm2DiffQty")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) +
        "</th></tr></thead><tbody>" + (rowsHtml || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") + '</tbody></table></div><p class="modal-error" id="sp2d-error"></p>',
      footer: footer,
    });
    modal.body.addEventListener("click", async function (e) {
      if (e.target && e.target.classList && e.target.classList.contains("sp-recount-line")) {
        var lineId = e.target.getAttribute("data-line-id");
        try {
          await api("PUT", "/api/v1/erp/wm/stocktaking/" + encodeURIComponent(planId) + "/recount", { lineIds: [lineId] });
          root.toast(t("savedOk"), "success");
          modal.close();
          if (onListDone) await onListDone();
          openPlanDetail(planId, onListDone);
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      }
    });
  }
  root.registerPage("erp/wm_stocktaking/index", renderStocktaking);

  // ==================== 2. 库存对账 /wm/reconciliation ====================
  var rcState = { page: 1, keyword: "", status: "" };

  async function renderReconciliation(container) {
    var latestBody = await api("GET", "/api/v1/erp/wm/reconciliation/latest-run");
    var latest = latestBody.data;
    var query = "?page=" + rcState.page + "&pageSize=10&keyword=" + encodeURIComponent(rcState.keyword) + (rcState.status ? "&status=" + encodeURIComponent(rcState.status) : "");
    var body = await api("GET", "/api/v1/erp/wm/reconciliation/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && rcState.page > 1) { rcState.page = 1; return renderReconciliation(container); }
    var reload = function () { return renderReconciliation(container); };
    var latestHtml = latest
      ? '<div class="detail-grid">' +
        '<div class="detail-item"><span class="detail-label">' + esc(t("colCode")) + '</span><span class="detail-value mono">' + esc(latest.recon_code || "—") + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("colCreatedAt")) + '</span><span class="detail-value mono">' + esc(formatTime(latest.checked_at)) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wm2LineCount")) + '</span><span class="detail-value num">' + esc(latest.dimension_count || 0) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wm2DiffQty")) + '</span><span class="detail-value num">' + esc(latest.difference_count || 0) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value">' + statusTag(latest.result) + "</span></div></div>"
      : '<div class="empty">' + esc(t("noData")) + "</div>";
    var rows = items.map(function (r) {
      var id = esc(String(r.recon_id));
      var actions = '<button type="button" class="btn-link" data-act="detail" data-id="' + id + '">' + esc(t("wm2View")) + "</button>";
      if (can("wm:reconciliation:remove")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + id + '">' + esc(t("delete")) + "</button>";
      return "<tr>" +
        '<td class="mono">' + esc(r.recon_code || "—") + "</td>" +
        '<td class="mono">' + esc(r.material_code || "—") + "</td>" +
        "<td>" + esc(r.material_name || "—") + "</td>" +
        '<td class="num">' + esc(formatQty(r.book_qty || 0)) + "</td>" +
        '<td class="num">' + esc(formatQty(r.tx_balance || 0)) + "</td>" +
        '<td class="num">' + esc(formatQty(r.diff_qty || 0)) + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        "<td>" + esc(r.remark || "—") + "</td>" +
        '<td class="actions-cell">' + actions + "</td></tr>";
    }).join("");
    var head = "";
    if (can("wm:reconciliation:edit")) head += '<button type="button" class="btn btn--primary" id="rc-run-btn">' + esc(t("wm2RunReconcile")) + "</button>";
    if (can("wm:reconciliation:export")) head += '<button type="button" class="btn" id="rc-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wm2ReconTitle"), t("wm2ReconDesc"), head) +
      '<section class="panel" style="margin-bottom:14px"><div class="toolbar"><div class="toolbar-group"><strong>' + esc(t("wm2LatestRun")) + "</strong></div></div>" + latestHtml + "</section>" +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="rc-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(rcState.keyword) + '">' +
      '<select class="select" id="rc-status-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") }, { value: "DIFF", label: "DIFF" }, { value: "MATCH", label: "MATCH" },
      ], rcState.status) + "</select>" +
      '<button type="button" class="btn" id="rc-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="rc-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + "</th><th>" + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("wm2BookQty")) + "</th><th>" +
      esc(t("wm2TxBalance")) + "</th><th>" + esc(t("wm2DiffQty")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("colRemark")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("rc", rcState.page, pages, total) + "</section>";
    var runBtn = container.querySelector("#rc-run-btn");
    if (runBtn) runBtn.addEventListener("click", async function () {
      runBtn.disabled = true;
      try {
        var res = await api("POST", "/api/v1/erp/wm/reconciliation/reconcile", {});
        var d = res.data || {};
        root.toast(t("wm2ReconcileDone", { code: d.recon_code || "", n: d.difference_count || 0 }), "success");
        await reload();
      } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); } finally { runBtn.disabled = false; }
    });
    var expBtn = container.querySelector("#rc-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try { await downloadXlsx("/api/v1/erp/wm/reconciliation/export?keyword=" + encodeURIComponent(rcState.keyword), "reconciliation.xlsx"); root.toast(t("savedOk"), "success"); }
      catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#rc-status-filter").addEventListener("change", function (e) { rcState.status = e.target.value; rcState.page = 1; reload(); });
    bindSearch(container, "rc", rcState, reload, function (s) { s.status = ""; });
    bindPager(container, "rc", rcState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.recon_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        try {
          if (act === "detail") {
            var res = await api("GET", "/api/v1/erp/wm/reconciliation/" + encodeURIComponent(id));
            var d = res.data || {};
            root.openModal({
              title: t("wm2ReconTitle") + " · " + (d.recon_code || ""), size: "lg",
              body: '<div class="detail-grid">' +
                '<div class="detail-item"><span class="detail-label">' + esc(t("colMaterialCode")) + '</span><span class="detail-value mono">' + esc(d.material_code || "—") + "</span></div>" +
                '<div class="detail-item"><span class="detail-label">' + esc(t("colMaterialName")) + '</span><span class="detail-value">' + esc(d.material_name || "—") + "</span></div>" +
                '<div class="detail-item"><span class="detail-label">' + esc(t("wm2BookQty")) + '</span><span class="detail-value num">' + esc(formatQty(d.book_qty || 0)) + "</span></div>" +
                '<div class="detail-item"><span class="detail-label">' + esc(t("wm2TxBalance")) + '</span><span class="detail-value num">' + esc(formatQty(d.tx_balance || 0)) + "</span></div>" +
                '<div class="detail-item"><span class="detail-label">' + esc(t("wm2DiffQty")) + '</span><span class="detail-value num">' + esc(formatQty(d.diff_qty || 0)) + "</span></div>" +
                '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value">' + statusTag(d.status) + "</span></div>" +
                '<div class="detail-item"><span class="detail-label">' + esc(t("colRemark")) + '</span><span class="detail-value">' + esc(d.remark || "—") + "</span></div></div>",
              footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
            });
            return;
          }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/reconciliation/" + encodeURIComponent(id));
            root.toast(t("deletedOk"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  root.registerPage("erp/wm_reconciliation/index", renderReconciliation);

  // ==================== 3. 库存估值 /wm/valuation ====================
  var vlState = { page: 1, keyword: "", warehouseId: "", categoryId: "" };

  async function renderValuation(container) {
    var opts = await fetchOptions();
    var query = "?page=" + vlState.page + "&pageSize=10&keyword=" + encodeURIComponent(vlState.keyword) +
      (vlState.warehouseId ? "&warehouseId=" + encodeURIComponent(vlState.warehouseId) : "") +
      (vlState.categoryId ? "&categoryId=" + encodeURIComponent(vlState.categoryId) : "");
    var body = await api("GET", "/api/v1/erp/wm/valuation/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && vlState.page > 1) { vlState.page = 1; return renderValuation(container); }
    var reload = function () { return renderValuation(container); };
    var rows = items.map(function (r) {
      var id = esc(String(r.stock_id));
      return "<tr>" +
        '<td class="mono">' + esc(r.material_code || "—") + "</td>" +
        "<td>" + esc(r.material_name || "—") + "</td>" +
        "<td>" + esc(r.material_spec || "—") + "</td>" +
        "<td>" + esc(r.base_uom_name || "—") + "</td>" +
        '<td class="num">' + esc(formatQty(r.stock_quantity || 0)) + "</td>" +
        '<td class="num">' + esc(formatQty(r.unit_cost || 0)) + "</td>" +
        '<td class="num">' + esc(formatQty(r.total_cost || 0)) + "</td>" +
        "<td>" + esc(r.warehouse_name || "—") + "</td>" +
        "<td>" + esc(r.location_name || "—") + "</td>" +
        '<td class="actions-cell"><button type="button" class="btn-link" data-act="detail" data-id="' + id + '">' + esc(t("wm2View")) + "</button></td></tr>";
    }).join("");
    var head = "";
    if (can("wm:valuation:export")) head += '<button type="button" class="btn" id="vl-export-btn">' + esc(t("wmExport")) + "</button>";
    container.innerHTML =
      pageHead(t("wm2ValuationTitle"), t("wm2ValuationDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="vl-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(vlState.keyword) + '">' +
      '<select class="select" id="vl-wh-filter">' + optionsHtml(whOptions(opts, true), vlState.warehouseId) + "</select>" +
      '<select class="select" id="vl-cat-filter">' + optionsHtml(categoryOptions(opts, true), vlState.categoryId) + "</select>" +
      '<button type="button" class="btn" id="vl-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="vl-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colSpec")) + "</th><th>" + esc(t("colUnit")) + "</th><th>" + esc(t("colStockQty")) + "</th><th>" +
      esc(t("wm2UnitCost")) + "</th><th>" + esc(t("wm2TotalCost")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("colLocation")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="10" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("vl", vlState.page, pages, total) + "</section>";
    var expBtn = container.querySelector("#vl-export-btn");
    if (expBtn) expBtn.addEventListener("click", async function () {
      try {
        await downloadXlsx("/api/v1/erp/wm/valuation/export?keyword=" + encodeURIComponent(vlState.keyword) +
          (vlState.warehouseId ? "&warehouseId=" + encodeURIComponent(vlState.warehouseId) : "") +
          (vlState.categoryId ? "&categoryId=" + encodeURIComponent(vlState.categoryId) : ""), "valuation.xlsx");
        root.toast(t("savedOk"), "success");
      } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    container.querySelector("#vl-wh-filter").addEventListener("change", function (e) { vlState.warehouseId = e.target.value; vlState.page = 1; reload(); });
    container.querySelector("#vl-cat-filter").addEventListener("change", function (e) { vlState.categoryId = e.target.value; vlState.page = 1; reload(); });
    bindSearch(container, "vl", vlState, reload, function (s) { s.warehouseId = ""; s.categoryId = ""; });
    bindPager(container, "vl", vlState, pages, reload);
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        try {
          var res = await api("GET", "/api/v1/erp/wm/valuation/" + encodeURIComponent(id));
          var d = res.data || {};
          root.openModal({
            title: t("wm2ValuationDetail"), size: "lg",
            body: '<div class="detail-grid">' +
              '<div class="detail-item"><span class="detail-label">' + esc(t("colMaterialCode")) + '</span><span class="detail-value mono">' + esc(d.material_code || "—") + "</span></div>" +
              '<div class="detail-item"><span class="detail-label">' + esc(t("colMaterialName")) + '</span><span class="detail-value">' + esc((d.material_name || "—") + " " + (d.material_spec || "")) + "</span></div>" +
              '<div class="detail-item"><span class="detail-label">' + esc(t("wm2BookQty")) + '</span><span class="detail-value num">' + esc(formatQty(d.stock_quantity || 0) + " " + (d.base_uom_name || "")) + "</span></div>" +
              '<div class="detail-item"><span class="detail-label">' + esc(t("colStockQty")) + " / " + esc(t("colQuantity")) + '</span><span class="detail-value num">' + esc(formatQty(d.reserved_quantity || 0)) + "</span></div>" +
              '<div class="detail-item"><span class="detail-label">' + esc(t("wm2UnitCost")) + '</span><span class="detail-value num">' + esc(formatQty(d.unit_cost || 0)) + "</span></div>" +
              '<div class="detail-item"><span class="detail-label">' + esc(t("wm2TotalCost")) + '</span><span class="detail-value num">' + esc(formatQty(d.total_cost || 0)) + "</span></div>" +
              '<div class="detail-item"><span class="detail-label">' + esc(t("colWarehouse")) + '</span><span class="detail-value">' + esc((d.warehouse_name || "—") + " / " + (d.location_name || "—")) + "</span></div>" +
              '<div class="detail-item"><span class="detail-label">' + esc(t("colBatchCode")) + '</span><span class="detail-value mono">' + esc(d.batch_code || "—") + "</span></div></div>",
            footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
          });
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  root.registerPage("erp/wm_valuation/index", renderValuation);

  // ==================== 4. 退料管理 /wm/material-return ====================
  var rtState = { page: 1, keyword: "", returnType: "", status: "" };

  function returnTypeLabel(value) {
    if (value === "GOOD") return t("wm2ReturnGood");
    if (value === "DEFECT") return t("wm2ReturnDefect");
    if (value === "SCRAP") return t("wm2ReturnScrap");
    return value || "—";
  }

  async function renderReturns(container) {
    var opts = await fetchOptions();
    var query = "?page=" + rtState.page + "&pageSize=10&keyword=" + encodeURIComponent(rtState.keyword) +
      (rtState.returnType ? "&returnType=" + encodeURIComponent(rtState.returnType) : "") +
      (rtState.status ? "&status=" + encodeURIComponent(rtState.status) : "");
    var body = await api("GET", "/api/v1/erp/wm/return/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && rtState.page > 1) { rtState.page = 1; return renderReturns(container); }
    var reload = function () { return renderReturns(container); };
    var rows = items.map(function (r) {
      var id = esc(String(r.return_id));
      return "<tr>" +
        '<td class="mono">' + esc(r.return_no || "—") + "</td>" +
        '<td><span class="tag tag--info">' + esc(returnTypeLabel(r.return_type)) + "</span></td>" +
        "<td>" + esc(r.warehouse_name || "—") + "</td>" +
        '<td class="mono">' + esc(r.source_doc || "—") + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        '<td class="mono">' + esc(r.return_date ? String(r.return_date).slice(0, 10) : "—") + "</td>" +
        '<td class="num">' + esc(r.line_count === null || r.line_count === undefined ? 0 : r.line_count) + "</td>" +
        "<td>" + esc(r.remark || "—") + "</td>" +
        '<td class="actions-cell"><button type="button" class="btn-link" data-act="detail" data-id="' + id + '">' + esc(t("wm2View")) + "</button></td></tr>";
    }).join("");
    var head = "";
    if (can("wm:materialReturn:add")) head += '<button type="button" class="btn btn--primary" id="rt-new-btn">' + esc(t("wm2NewReturn")) + "</button>";
    container.innerHTML =
      pageHead(t("wm2ReturnTitle"), t("wm2ReturnDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="rt-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(rtState.keyword) + '">' +
      '<select class="select" id="rt-type-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") }, { value: "GOOD", label: returnTypeLabel("GOOD") }, { value: "DEFECT", label: returnTypeLabel("DEFECT") }, { value: "SCRAP", label: returnTypeLabel("SCRAP") },
      ], rtState.returnType) + "</select>" +
      '<select class="select" id="rt-status-filter">' + optionsHtml([
        { value: "", label: t("wmAllStatus") }, { value: "DRAFT", label: "DRAFT" }, { value: "COMPLETED", label: "COMPLETED" },
      ], rtState.status) + "</select>" +
      '<button type="button" class="btn" id="rt-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="rt-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + "</th><th>" + esc(t("wm2ReturnType")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("colSourceDoc")) + "</th><th>" +
      esc(t("colStatus")) + "</th><th>" + esc(t("wmArrivalDate")) + "</th><th>" + esc(t("wm2LineCount")) + "</th><th>" + esc(t("colRemark")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("rt", rtState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#rt-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openReturnEditor(opts, reload); });
    container.querySelector("#rt-type-filter").addEventListener("change", function (e) { rtState.returnType = e.target.value; rtState.page = 1; reload(); });
    container.querySelector("#rt-status-filter").addEventListener("change", function (e) { rtState.status = e.target.value; rtState.page = 1; reload(); });
    bindSearch(container, "rt", rtState, reload, function (s) { s.returnType = ""; s.status = ""; });
    bindPager(container, "rt", rtState, pages, reload);
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", function () { openReturnDetail(button.getAttribute("data-id"), reload); });
    });
  }

  async function openReturnDetail(returnId, onListDone) {
    var res = await api("GET", "/api/v1/erp/wm/return/" + encodeURIComponent(returnId));
    var d = res.data || {};
    var lines = d.lines || [];
    var canRelease = can("wm:materialReturn:qualityRelease");
    var rows = lines.map(function (l) {
      var releaseBtn = "";
      if (l.quality_status === "PENDING_RELEASE" && canRelease) {
        releaseBtn = '<button type="button" class="btn-link rt-release-btn" data-return-id="' + esc(String(d.return_id)) + '" data-line-id="' + esc(String(l.line_id)) + '">' + esc(t("wm2QualityRelease")) + "</button>";
      }
      return "<tr>" +
        '<td class="mono">' + esc(l.original_issue_code || "—") + "</td>" +
        '<td class="mono">' + esc(l.material_code || "—") + "</td>" +
        "<td>" + esc(l.material_name || "—") + "</td>" +
        '<td class="num">' + esc(formatQty(l.quantity || 0)) + "</td>" +
        '<td class="mono">' + esc(l.location_code || "—") + "</td>" +
        "<td>" + statusTag(l.source_status) + "</td>" +
        "<td>" + (l.quality_status ? statusTag(l.quality_status) : "—") + "</td>" +
        "<td>" + esc(l.quality_release_reason || "—") + "</td>" +
        '<td class="actions-cell">' + (releaseBtn || "—") + "</td></tr>";
    }).join("");
    var modal = root.openModal({
      title: t("wm2ReturnDetail") + " · " + (d.return_no || ""), size: "lg",
      body: '<div class="detail-grid" style="margin-bottom:8px">' +
        '<div class="detail-item"><span class="detail-label">' + esc(t("wm2ReturnType")) + '</span><span class="detail-value">' + esc(returnTypeLabel(d.return_type)) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("colWarehouse")) + '</span><span class="detail-value">' + esc((d.warehouse_code || "") + " " + (d.warehouse_name || "")) + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("colSourceDoc")) + '</span><span class="detail-value mono">' + esc(d.source_doc || "—") + "</span></div>" +
        '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value">' + statusTag(d.status) + "</span></div></div>" +
        '<div class="table-wrap"><table><thead><tr><th>' + esc(t("wm2SourceTx")) + "</th><th>" + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colQuantity")) + "</th><th>" + esc(t("colLocation")) +
        "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("wm2QualityStatus")) + "</th><th>" + esc(t("wm2ReleaseReason")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
        (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") + '</tbody></table></div><p class="modal-error" id="rtd-error"></p>',
      footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
    });
    modal.body.addEventListener("click", function (e) {
      if (e.target && e.target.classList && e.target.classList.contains("rt-release-btn")) {
        var rid = e.target.getAttribute("data-return-id");
        var lid = e.target.getAttribute("data-line-id");
        modal.close();
        root.openModal({
          title: t("wm2QualityRelease"),
          body: '<label class="field-row field-row--full"><span class="field-label">' + esc(t("wm2ReleaseReason")) + '<span class="req">*</span></span><textarea class="input" id="rt-rel-reason" rows="3"></textarea></label><p class="modal-error" id="rt-rel-error"></p>',
          footer: [
            { label: t("cancel"), onClick: function (h) { h.close(); } },
            {
              label: t("wm2QualityRelease"), kind: "primary", id: "rt-rel-save",
              onClick: async function (h, btn) {
                var errEl = h.body.querySelector("#rt-rel-error"); errEl.textContent = "";
                var reason = h.body.querySelector("#rt-rel-reason").value.trim();
                if (!reason) { errEl.textContent = t("billRequired"); return; }
                btn.disabled = true;
                try {
                  await api("POST", "/api/v1/erp/wm/return-quality/" + encodeURIComponent(rid) + "/lines/" + encodeURIComponent(lid) + "/release", { reason: reason });
                  root.toast(t("savedOk"), "success");
                  h.close();
                  if (onListDone) await onListDone();
                  openReturnDetail(rid, onListDone);
                } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
              },
            },
          ],
        });
      }
    });
  }

  async function openReturnEditor(opts, onDone) {
    var lines = [];
    var pendingSources = [];
    var modal = root.openModal({
      title: t("wm2NewReturn"), size: "lg",
      body: '<div class="form-grid">' +
        fieldHtml(t("colWarehouse"), selectHtml("rt2-wh", whOptions(opts, false), ""), { required: true }) +
        fieldHtml(t("wm2ReturnType"), enumSelect("rt2-type", [["GOOD", returnTypeLabel("GOOD")], ["DEFECT", returnTypeLabel("DEFECT")], ["SCRAP", returnTypeLabel("SCRAP")]], "GOOD")) +
        fieldHtml(t("wmArrivalDate"), '<input class="input" type="date" id="rt2-date" value="' + todayStr() + '">') +
        fieldHtml(t("colRemark"), '<input class="input" id="rt2-remark">') +
        '</div>' +
        '<div class="field-row field-row--full" style="margin-top:10px"><span class="field-label">' + esc(t("wm2SourceTx")) + '</span>' +
        '<div class="toolbar" style="margin-bottom:6px"><div class="toolbar-group">' +
        '<select class="select" id="rt2-source" style="min-width:320px"></select>' +
        '<input class="input input--num" id="rt2-qty" inputmode="decimal" style="max-width:100px" placeholder="' + esc(t("colQuantity")) + '" value="1">' +
        '<select class="select" id="rt2-loc"></select>' +
        '<button type="button" class="btn btn--sm" id="rt2-add-line">+ ' + esc(t("wm2AddRow")) + "</button>" +
        '</div></div><div id="rt2-lines"></div><p class="panel-note" id="rt2-hint"></p></div>' +
        '<p class="modal-error" id="rt2-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "rt2-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#rt2-error"); errEl.textContent = "";
            if (lines.length === 0) { errEl.textContent = t("billRequired"); return; }
            var payload = {
              warehouseId: h.body.querySelector("#rt2-wh").value,
              returnType: h.body.querySelector("#rt2-type").value,
              returnDate: h.body.querySelector("#rt2-date").value,
              remark: h.body.querySelector("#rt2-remark").value.trim(),
              lines: lines.map(function (l) {
                var item = { originalIssueTxId: l.txId, quantity: l.qty };
                if (l.locationId) item.locationId = l.locationId;
                return item;
              }),
            };
            if (!payload.warehouseId) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/return", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });

    var whSel = modal.body.querySelector("#rt2-wh");
    var typeSel = modal.body.querySelector("#rt2-type");
    var srcSel = modal.body.querySelector("#rt2-source");
    var locSel = modal.body.querySelector("#rt2-loc");
    var hint = modal.body.querySelector("#rt2-hint");
    var renderLines = function () {
      var box = modal.body.querySelector("#rt2-lines");
      if (!lines.length) { box.innerHTML = ""; return; }
      box.innerHTML = '<table><thead><tr><th>' + esc(t("wm2SourceTx")) + "</th><th>" + esc(t("colQuantity")) + "</th><th>" + esc(t("colLocation")) + "</th><th></th></tr></thead><tbody>" +
        lines.map(function (l, idx) {
          return '<tr><td class="mono">' + esc(l.label) + '</td><td class="num">' + esc(l.qty) + "</td><td>" + esc(l.locLabel || "—") + '</td><td><button type="button" class="btn btn--sm rt2-remove" data-idx="' + idx + '">×</button></td></tr>';
        }).join("") + "</tbody></table>";
    };
    var loadLocations = async function () {
      var whId = whSel.value; var rt = typeSel.value;
      if (!whId || rt === "SCRAP") { locSel.innerHTML = ""; locSel.disabled = true; return; }
      locSel.disabled = false;
      var res = await api("GET", "/api/v1/erp/wm/return/target-locations?warehouseId=" + encodeURIComponent(whId) + "&returnType=" + encodeURIComponent(rt));
      var list = (res.data || []).map(function (x) { return { value: String(x.location_id), label: (x.location_code || "") + " " + (x.location_name || "") }; });
      locSel.innerHTML = optionsHtml(list, list[0] ? list[0].value : "");
    };
    var loadSources = async function () {
      var whId = whSel.value;
      if (!whId) return;
      var res = await api("GET", "/api/v1/erp/wm/return/issue-sources?warehouseId=" + encodeURIComponent(whId) + "&page=1&pageSize=50");
      pendingSources = (res.data && res.data.items) || [];
      var bound = pendingSources.filter(function (s) { return s.source_status === "BOUND"; });
      srcSel.innerHTML = optionsHtml(bound.map(function (s) {
        return { value: String(s.original_issue_tx_id), label: (s.original_issue_code || "") + " | " + (s.material_code || "") + " | " + t("colStockQty") + " " + formatQty(s.returnable_quantity || 0) };
      }), "");
      hint.textContent = bound.length ? "" : t("wm2NoSources");
    };
    whSel.addEventListener("change", async function () { await loadSources(); await loadLocations(); });
    typeSel.addEventListener("change", loadLocations);
    modal.body.querySelector("#rt2-add-line").addEventListener("click", function () {
      var txId = srcSel.value;
      var source = pendingSources.filter(function (s) { return String(s.original_issue_tx_id) === String(txId); })[0];
      if (!source) { hint.textContent = t("wm2NoSources"); return; }
      var qty = modal.body.querySelector("#rt2-qty").value.trim();
      if (!qty) return;
      var locId = typeSel.value === "SCRAP" ? "" : locSel.value;
      var locText = typeSel.value === "SCRAP" ? "—" : (locSel.options.length ? locSel.options[locSel.selectedIndex].text : "");
      lines.push({ txId: txId, qty: qty, locationId: locId, label: srcSel.options[srcSel.selectedIndex] ? srcSel.options[srcSel.selectedIndex].text : txId, locLabel: locText });
      renderLines();
    });
    modal.body.addEventListener("click", function (e) {
      if (e.target && e.target.classList && e.target.classList.contains("rt2-remove")) {
        lines.splice(Number(e.target.getAttribute("data-idx")), 1);
        renderLines();
      }
    });
  }
  root.registerPage("erp/wm_return/index", renderReturns);

  // ==================== 5. 上料交接 /wm/handover ====================
  var hoState = { page: 1, keyword: "", woNo: "" };

  async function renderHandovers(container) {
    var opts = await fetchOptions();
    var query = "?page=" + hoState.page + "&pageSize=10&keyword=" + encodeURIComponent(hoState.keyword) + (hoState.woNo ? "&woNo=" + encodeURIComponent(hoState.woNo) : "");
    var body = await api("GET", "/api/v1/erp/wm/handover/list" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && hoState.page > 1) { hoState.page = 1; return renderHandovers(container); }
    var reload = function () { return renderHandovers(container); };
    var rows = items.map(function (r) {
      var id = esc(String(r.handover_id));
      return "<tr>" +
        '<td class="mono">' + esc(r.handover_no || "—") + "</td>" +
        '<td class="mono">' + esc(r.wo_no || "—") + "</td>" +
        "<td>" + esc((r.warehouse_code || "") + " " + (r.warehouse_name || "")) + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        '<td class="mono">' + esc(formatTime(r.handover_time)) + "</td>" +
        '<td class="num">' + esc(r.line_count === null || r.line_count === undefined ? 0 : r.line_count) + "</td>" +
        "<td>" + esc(r.remark || "—") + "</td>" +
        '<td class="actions-cell"><button type="button" class="btn-link" data-act="detail" data-id="' + id + '">' + esc(t("wm2View")) + "</button></td></tr>";
    }).join("");
    var head = "";
    if (can("wm:materialHandover:add")) head += '<button type="button" class="btn btn--primary" id="ho-new-btn">' + esc(t("wm2NewHandover")) + "</button>";
    container.innerHTML =
      pageHead(t("wm2HandoverTitle"), t("wm2HandoverDesc"), head) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="ho-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(hoState.keyword) + '">' +
      '<input class="input" id="ho-wo" placeholder="' + esc(t("colCode")) + ' / WO" value="' + esc(hoState.woNo) + '">' +
      '<button type="button" class="btn" id="ho-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="ho-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + "</th><th>WO</th><th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("wm2OrderDate")) + "</th><th>" + esc(t("wm2LineCount")) + "</th><th>" + esc(t("colRemark")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("ho", hoState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#ho-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openHandoverEditor(opts, reload); });
    container.querySelector("#ho-wo").addEventListener("change", function (e) { hoState.woNo = e.target.value.trim(); hoState.page = 1; reload(); });
    bindSearch(container, "ho", hoState, reload, function (s) { s.woNo = ""; });
    bindPager(container, "ho", hoState, pages, reload);
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        try {
          var res = await api("GET", "/api/v1/erp/wm/handover/" + encodeURIComponent(id));
          var d = res.data || {};
          var lines = d.lines || [];
          var lineRows = lines.map(function (l) {
            return "<tr><td>" + esc((l.material_code || "") + " " + (l.material_name || "")) + '</td><td class="num">' + esc(formatQty(l.quantity || 0)) + '</td><td class="mono">' + esc((l.from_location_code || "—") + " / " + (l.to_location_code || "—")) + "</td><td>" + esc(l.remark || "—") + "</td></tr>";
          }).join("");
          root.openModal({
            title: t("wm2HandoverDetail") + " · " + (d.handover_no || ""), size: "lg",
            body: '<div class="detail-grid" style="margin-bottom:8px">' +
              '<div class="detail-item"><span class="detail-label">WO</span><span class="detail-value mono">' + esc(d.wo_no || "—") + "</span></div>" +
              '<div class="detail-item"><span class="detail-label">' + esc(t("colWarehouse")) + '</span><span class="detail-value">' + esc((d.warehouse_code || "") + " " + (d.warehouse_name || "")) + "</span></div>" +
              '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value">' + statusTag(d.status) + "</span></div>" +
              '<div class="detail-item"><span class="detail-label">' + esc(t("colRemark")) + '</span><span class="detail-value">' + esc(d.remark || "—") + "</span></div></div>" +
              '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterial")) + "</th><th>" + esc(t("colQuantity")) + "</th><th>" + esc(t("wm2FromLocation")) + " / " + esc(t("wm2ToLocation")) + "</th><th>" + esc(t("colRemark")) + "</th></tr></thead><tbody>" +
              (lineRows || '<tr><td colspan="4" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>",
            footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
          });
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openHandoverEditor(opts, onDone) {
    var lines = [];
    var locations = [];
    var materials = materialOptions(opts, false);
    var modal = root.openModal({
      title: t("wm2NewHandover"), size: "lg",
      body: '<div class="form-grid">' +
        fieldHtml(t("colWarehouse"), selectHtml("ho2-wh", whOptions(opts, false), ""), { required: true }) +
        fieldHtml("WO No.", '<input class="input" id="ho2-wo">') +
        fieldHtml(t("colRemark"), '<input class="input" id="ho2-remark">') +
        '</div><div class="field-row field-row--full" style="margin-top:10px"><span class="field-label">' + esc(t("wmLines")) + '</span>' +
        '<div class="toolbar" style="margin-bottom:6px"><div class="toolbar-group">' +
        '<select class="select" id="ho2-material" style="min-width:200px">' + optionsHtml(materials, "") + "</select>" +
        '<input class="input input--num" id="ho2-qty" inputmode="decimal" style="max-width:90px" value="1">' +
        '<select class="select" id="ho2-from"></select>' +
        '<select class="select" id="ho2-to"></select>' +
        '<button type="button" class="btn btn--sm" id="ho2-add-line">+ ' + esc(t("wm2AddRow")) + "</button></div></div>" +
        '<div id="ho2-lines"></div></div><p class="modal-error" id="ho2-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "ho2-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#ho2-error"); errEl.textContent = "";
            if (lines.length === 0) { errEl.textContent = t("billRequired"); return; }
            var payload = {
              warehouseId: h.body.querySelector("#ho2-wh").value,
              woNo: h.body.querySelector("#ho2-wo").value.trim(),
              remark: h.body.querySelector("#ho2-remark").value.trim(),
              lines: lines.map(function (l) { return { materialId: l.materialId, quantity: l.qty, fromLocationId: l.fromId, toLocationId: l.toId }; }),
            };
            if (!payload.warehouseId) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/handover", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    var whSel = modal.body.querySelector("#ho2-wh");
    var fromSel = modal.body.querySelector("#ho2-from");
    var toSel = modal.body.querySelector("#ho2-to");
    var renderLines = function () {
      var box = modal.body.querySelector("#ho2-lines");
      if (!lines.length) { box.innerHTML = ""; return; }
      box.innerHTML = '<table><thead><tr><th>' + esc(t("colMaterial")) + "</th><th>" + esc(t("colQuantity")) + "</th><th>" + esc(t("wm2FromLocation")) + "</th><th>" + esc(t("wm2ToLocation")) + "</th><th></th></tr></thead><tbody>" +
        lines.map(function (l, idx) {
          return '<tr><td>' + esc(l.matLabel) + '</td><td class="num">' + esc(l.qty) + "</td><td class=\"mono\">" + esc(l.fromLabel) + '</td><td class="mono">' + esc(l.toLabel) + '</td><td><button type="button" class="btn btn--sm ho2-remove" data-idx="' + idx + '">×</button></td></tr>';
        }).join("") + "</tbody></table>";
    };
    whSel.addEventListener("change", async function () {
      var whId = whSel.value;
      if (!whId) { locations = []; fromSel.innerHTML = ""; toSel.innerHTML = ""; return; }
      locations = await loadLocationsByWarehouse(whId);
      var html = optionsHtml(locations, locations[0] ? locations[0].value : "");
      fromSel.innerHTML = html;
      toSel.innerHTML = optionsHtml(locations, locations[1] ? locations[1].value : (locations[0] ? locations[0].value : ""));
    });
    modal.body.querySelector("#ho2-add-line").addEventListener("click", function () {
      var matSel = modal.body.querySelector("#ho2-material");
      var qty = modal.body.querySelector("#ho2-qty").value.trim();
      if (!matSel.value || !qty || !fromSel.value || !toSel.value) { modal.body.querySelector("#ho2-error").textContent = t("billRequired"); return; }
      modal.body.querySelector("#ho2-error").textContent = "";
      lines.push({
        materialId: matSel.value, qty: qty, fromId: fromSel.value, toId: toSel.value,
        matLabel: matSel.options[matSel.selectedIndex].text,
        fromLabel: fromSel.options[fromSel.selectedIndex].text,
        toLabel: toSel.options[toSel.selectedIndex].text,
      });
      renderLines();
    });
    modal.body.addEventListener("click", function (e) {
      if (e.target && e.target.classList && e.target.classList.contains("ho2-remove")) {
        lines.splice(Number(e.target.getAttribute("data-idx")), 1);
        renderLines();
      }
    });
  }
  root.registerPage("erp/wm_handover/index", renderHandovers);

  // ==================== 6. 追溯审计 /wm/trace-audit ====================
  var trState = { page: 1, materialId: "" };

  async function renderTraceAudit(container) {
    var opts = await fetchOptions();
    var query = "?page=" + trState.page + "&pageSize=10" + (trState.materialId ? "&materialId=" + encodeURIComponent(trState.materialId) : "");
    var body = await api("GET", "/api/v1/erp/wm/trace/repair/runs" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && trState.page > 1) { trState.page = 1; return renderTraceAudit(container); }
    var reload = function () { return renderTraceAudit(container); };
    var rows = items.map(function (r) {
      var id = esc(String(r.audit_id || ""));
      return "<tr>" +
        '<td class="mono" style="font-size:11px">' + esc(r.audit_id || "—") + "</td>" +
        '<td class="mono">' + esc(r.material_id === null || r.material_id === undefined ? t("wm2AuditAll") : String(r.material_id)) + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        "<td>" + esc(r.summary || "—") + "</td>" +
        '<td class="mono">' + esc(formatTime(r.created_at)) + "</td>" +
        '<td class="actions-cell"><button type="button" class="btn-link" data-act="detail" data-id="' + id + '">' + esc(t("wm2ViewReport")) + "</button></td></tr>";
    }).join("");
    var head = "";
    if (can("wm:trace:audit")) head += '<button type="button" class="btn btn--primary" id="tr-run-btn">' + esc(t("wm2RunAudit")) + "</button>";
    container.innerHTML =
      pageHead(t("wm2TraceTitle"), t("wm2TraceDesc"), head) +
      '<section class="panel" style="margin-bottom:14px"><div class="toolbar"><div class="toolbar-group">' +
      '<label class="field-label" style="margin-right:4px">' + esc(t("colMaterial")) + "</label>" +
      '<select class="select" id="tr-material-filter">' + optionsHtml(materialOptions(opts, true).map(function (m, i) { return i === 0 ? { value: "", label: t("wm2AuditAll") } : m; }), trState.materialId) + "</select>" +
      '<button type="button" class="btn" id="tr-filter-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="tr-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div></section>" +
      '<section class="panel"><div class="table-wrap"><table><thead><tr><th>' + esc(t("wm2RunNo")) + "</th><th>" + esc(t("colMaterial")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("colRemark")) + "</th><th>" + esc(t("colCreatedAt")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="6" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      pagerHtml("tr", trState.page, pages, total) + "</section>";
    var runBtn = container.querySelector("#tr-run-btn");
    if (runBtn) runBtn.addEventListener("click", async function () {
      var mat = container.querySelector("#tr-material-filter").value;
      runBtn.disabled = true;
      try {
        var res = await api("POST", "/api/v1/erp/wm/trace/repair/audit", { materialId: mat ? mat : null });
        var d = res.data || {};
        root.toast(t("wm2AuditDone", { id: d.runId || "" }), "success");
        await reload();
      } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); } finally { runBtn.disabled = false; }
    });
    container.querySelector("#tr-filter-btn").addEventListener("click", function () { trState.materialId = container.querySelector("#tr-material-filter").value; trState.page = 1; reload(); });
    container.querySelector("#tr-reset-btn").addEventListener("click", function () { trState.materialId = ""; trState.page = 1; reload(); });
    bindPager(container, "tr", trState, pages, reload);
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        try {
          var res = await api("GET", "/api/v1/erp/wm/trace/repair/runs/" + encodeURIComponent(id));
          var rep = res.data || {};
          var findings = rep.items || [];
          var totals = rep.totals || [];
          var gaps = rep.legacyGaps || [];
          var findingRows = findings.map(function (f) {
            return '<tr><td class="mono">' + esc(f.code || "") + '</td><td class="num">' + esc(f.count || "0") + "</td><td>" + statusTag(f.status) + "</td><td>" + esc(f.description || "") + "</td></tr>";
          }).join("");
          var totalRows = totals.slice(0, 30).map(function (x) {
            return '<tr><td class="mono">' + esc(x.materialId || "—") + '</td><td class="mono">' + esc(x.warehouseId || "—") + '</td><td class="mono">' + esc(x.batchId || "—") + '</td><td class="num">' + esc(formatQty(x.quantity || 0)) + '</td><td class="num">' + esc(formatQty(x.reservedQuantity || 0)) + '</td><td class="num">' + esc(formatQty(x.amount || 0)) + "</td></tr>";
          }).join("");
          root.openModal({
            title: t("wm2AuditReport") + " · " + (rep.runId || ""), size: "lg",
            body: '<p style="margin-bottom:8px">' + esc(rep.summary || "") + "</p>" +
              '<h4 style="margin:8px 0 4px">' + esc(t("wm2AuditFindings")) + "</h4>" +
              '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + '</th><th class="num">' + esc(t("colQuantity")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("colRemark")) + "</th></tr></thead><tbody>" +
              (findingRows || '<tr><td colspan="4" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
              '<h4 style="margin:10px 0 4px">' + esc(t("wm2AuditTotals")) + (rep.truncated ? " (truncated)" : "") + "</h4>" +
              '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterial")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("colBatchCode")) + '</th><th class="num">' + esc(t("wm2BookQty")) + '</th><th class="num">' + esc(t("colReservedQty")) + '</th><th class="num">' + esc(t("colAmount")) + "</th></tr></thead><tbody>" +
              (totalRows || '<tr><td colspan="6" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
              '<h4 style="margin:10px 0 4px">' + esc(t("wm2AuditGaps")) + "</h4><ul>" + gaps.map(function (g) { return "<li>" + esc(g) + "</li>"; }).join("") + "</ul>",
            footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
          });
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  root.registerPage("erp/wm_trace_audit/index", renderTraceAudit);
})();
