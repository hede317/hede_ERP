(function () {
  "use strict";

  // Day 23 / Batch B-8：委外发料 / 委外收货弹窗（挂在委外加工单列表行操作）。
  // 对应后端 WmSubcontractIssueController / WmSubcontractReceiveController 19 个接口。
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var can = function (perm) { return root.can ? root.can(perm) : true; };
  var canRead = function () { return can("prd:subcontract:query") || can("prd:subcontract:list"); };
  var canIssue = function () { return can("prd:subcontract:issue"); };
  var canReceive = function () { return can("prd:subcontract:receive"); };

  var WM8_TEXTS = {
    wmScFlowAction: ["委外收发", "Issue & Receive", "Emitir e Receber", "Émission et Réception", "اجراء و وصولی", "ইস্যু ও গ্রহণ"],
    wmScFlowTitle: ["委外发料与收货", "Subcontract Issue & Receive", "Emissão e Recebimento de Subcontratação", "Émission et réception de sous-traitance", "سب کنٹریکٹ اجراء و وصولی", "সাবকন্ট্রাক্ট ইস্যু ও গ্রহণ"],
    wmScIssueSection: ["委外发料单", "Subcontract Issue Notes", "Notas de Emissão", "Bons de sortie", "اجراء نوٹس", "ইস্যু নোট"],
    wmScReceiveSection: ["委外收货单", "Subcontract Receive Notes", "Notas de Recebimento", "Bons de réception", "رسید نوٹس", "প্রাপ্তি নোট"],
    wmScCreateIssue: ["按备料建议生成发料单", "Create Issue from Suggestions", "Criar Emissão pelas Sugestões", "Créer un bon depuis les suggestions", "تجاویز سے اجراء نوٹ بنائیں", "সাজেশন থেকে ইস্যু তৈরি করুন"],
    wmScCreateReceive: ["新建收货单", "New Receive Note", "Novo Recebimento", "Nouveau bon de réception", "نئی رسید نوٹ", "নতুন প্রাপ্তি নোট"],
    wmScReceiveQty: ["收货数量", "Receive Quantity", "Quantidade Recebida", "Quantité reçue", "وصولی مقدار", "গ্রহণ পরিমাণ"],
    wmScReceiveLocation: ["入库库位（可选）", "Receiving Location (optional)", "Local de recebimento (opcional)", "Emplacement (facultatif)", "مقام (اختیاری)", "অবস্থান (ঐচ্ছিক)"],
    wmScPost: ["过账", "Post", "Processar", "Comptabiliser", "پوسٹ کریں", "পোস্ট"],
    wmScDelete: ["删除", "Delete", "Excluir", "Supprimer", "حذف کریں", "মুছুন"],
    wmScEnsureIqc: ["补建检验", "Create Inspection", "Criar Inspeção", "Créer inspection", "معائنہ بنائیں", "পরীক্ষা তৈরি"],
    wmScNoIssues: ["暂无发料单", "No issue notes", "Sem notas de emissão", "Aucun bon de sortie", "کوئی اجراء نوٹ نہیں", "কোনো ইস্যু নোট নেই"],
    wmScNoReceives: ["暂无收货单", "No receive notes", "Sem notas de recebimento", "Aucun bon de réception", "کوئی رسید نوٹ نہیں", "কোনো প্রাপ্তি নোট নেই"],
    wmScIssueCreated: ["发料单已创建", "Issue note created", "Nota de emissão criada", "Bon de sortie créé", "اجراء نوٹ بنا", "ইস্যু নোট তৈরি"],
    wmScReceiveCreated: ["收货单已创建", "Receive note created", "Nota de recebimento criada", "Bon de réception créé", "رسید نوٹ بن گئی", "প্রাপ্তি নোট তৈরি"],
    wmScPostedOk: ["过账成功", "Posted successfully", "Processado com sucesso", "Comptabilisé avec succès", "کامیابی سے پوسٹ ہوا", "সফলভাবে পোস্ট হয়েছে"],
    wmScDeletedOk: ["已删除", "Deleted", "Excluído", "Supprimé", "حذف ہو گیا", "মুছে ফেলা হয়েছে"],
    wmScIqcCreated: ["检验单已创建", "Inspection created", "Inspeção criada", "Inspection créée", "معائنہ بن گیا", "পরীক্ষা তৈরি হয়েছে"],
    wmScNoSuggestion: ["没有可发料的剩余需求", "No remaining demand to issue", "Sem demanda restante", "Aucun besoin restant", "کوئی باقی طلب نہیں", "কোনো অবশিষ্ট চাহিদা নেই"],
    wmScColNo: ["单号", "No.", "Nº", "N°", "نمبر", "নম্বর"],
    wmScColStatus: ["状态", "Status", "Status", "Statut", "حالت", "অবস্থা"],
    wmScColQty: ["数量", "Qty", "Qtd", "Qté", "مقدار", "পরিমাণ"],
    wmScColIqc: ["质检状态", "IQC Status", "Status IQC", "Statut IQC", "IQC حالت", "IQC অবস্থা"],
    wmScColActions: ["操作", "Actions", "Ações", "Actions", "کارروائیاں", "কার্যক্রম"],
    wmScColDate: ["日期", "Date", "Data", "Date", "تاریخ", "তারিখ"],
    wmScStatusDRAFT: ["草稿", "Draft", "Rascunho", "Brouillon", "ڈرافٹ", "খসড়া"],
    wmScStatusPOSTED: ["已过账", "Posted", "Processado", "Comptabilisé", "پوسٹ شدہ", "পোস্ট হয়েছে"],
    wmScStatusDISPOSED: ["已处置", "Disposed", "Descartado", "Traité", "کارروائی شدہ", "নিষ্পত্তি হয়েছে"],
    wmScStatusEXECUTING: ["执行中", "Executing", "Executando", "En cours", "جاری", "চলমান"],
    wmScQtyRequired: ["请输入大于 0 的收货数量", "Enter a receive quantity greater than 0", "Informe uma quantidade maior que 0", "Saisissez une quantité supérieure à 0", "صفر سے زیادہ مقدار درج کریں", "শূন্যের বেশি পরিমাণ দিন"],
    wmScConfirmDelete: ["确定删除该草稿吗？", "Delete this draft?", "Excluir este rascunho?", "Supprimer ce brouillon ?", "یہ ڈرافٹ حذف کریں؟", "এই খসড়া মুছে ফেলবেন?"],
    wmScIqcEXEMPT: ["免检", "Exempt", "Isento", "Dispensé", "معاف", "অব্যাহতি"],
    wmScIqcNEEDS_IQC: ["待建检验", "Needs IQC", "Precisa de IQC", "IQC requis", "معائنہ درکار", "পরীক্ষা প্রয়োজন"],
    wmScIqcPENDING: ["待检", "Pending", "Pendente", "En attente", "زیر التواء", "অপেক্ষমাণ"],
    wmScIqcQUALIFIED: ["合格", "Qualified", "Aprovado", "Conforme", "کوالیفائیڈ", "যোগ্য"],
    wmScIqcUNQUALIFIED: ["不合格", "Unqualified", "Reprovado", "Non conforme", "نااہل", "অযোগ্য"],
    wmScIqcHISTORICAL_REVIEW: ["历史复核", "Historical review", "Revisão histórica", "Revue historique", "تاریخی جائزہ", "ঐতিহাসিক পর্যালোচনা"],
    wmScDetail: ["详情", "Detail", "Detalhe", "Détail", "تفصیل", "বিস্তারিত"],
    wmScIssueDetailTitle: ["发料单详情", "Issue Note Detail", "Detalhe da Emissão", "Détail du bon de sortie", "اجراء نوٹ کی تفصیل", "ইস্যু নোটের বিবরণ"],
    wmScReceiveDetailTitle: ["收货单详情", "Receive Note Detail", "Detalhe do Recebimento", "Détail du bon de réception", "رسید نوٹ کی تفصیل", "প্রাপ্তি নোটের বিবরণ"],
    wmScCustomIssue: ["手工发料 / 批次分配", "Manual Issue / Batch Allocation", "Emissão manual / Alocação de lote", "Émission manuelle / Allocation de lot", "دستی اجراء / بیچ تقسیم", "ম্যানুয়াল ইস্যু / ব্যাচ বরাদ্দ"],
    wmScCustomIssueTitle: ["手工设置发料数量与批次分配", "Manual Issue Quantity & Batch Allocation", "Quantidade manual e alocação de lote", "Quantité manuelle et allocation de lot", "دستی مقدار و بیچ تقسیم", "ম্যানুয়াল পরিমাণ ও ব্যাচ বরাদ্দ"],
    wmScIssueQtyLabel: ["发料数量", "Issue Qty", "Qtd. emitida", "Qté sortie", "اجراء مقدار", "ইস্যু পরিমাণ"],
    wmScAllocJson: ["批次分配 JSON（可选）", "Allocation JSON (optional)", "JSON de alocação (opcional)", "JSON d'allocation (facultatif)", "تقسیم JSON (اختیاری)", "বরাদ্দ JSON (ঐচ্ছিক)"],
    wmScAllocHint: ["留空按 FEFO 自动扣减；填写 [{\"stock_id\":\"...\",\"deduct_qty\":\"1\"}]", "Blank = FEFO auto deduction; [{\"stock_id\":\"...\",\"deduct_qty\":\"1\"}]", "Vazio = dedução FEFO automática; [{\"stock_id\":\"...\",\"deduct_qty\":\"1\"}]", "Vide = déduction FEFO auto ; [{\"stock_id\":\"...\",\"deduct_qty\":\"1\"}]", "خالی = خودکار FEFO؛ [{\"stock_id\":\"...\",\"deduct_qty\":\"1\"}]", "খালি = স্বয়ংক্রিয় FEFO; [{\"stock_id\":\"...\",\"deduct_qty\":\"1\"}]"],
    wmScIssueCreatedOk: ["发料单已创建", "Issue note created", "Nota de emissão criada", "Bon de sortie créé", "اجراء نوٹ بنا", "ইস্যু নোট তৈরি"],
    wmScDispositions: ["拒收处置", "Rejection Disposition", "Disposição de Rejeição", "Disposition de rejet", "مستردگی کارروائی", "প্রত্যাখ্যান নিষ্পত্তি"],
    wmScDispositionsTitle: ["拒收处置与后续收货", "Rejection Disposition & Follow-up", "Disposição e Recebimento Seguinte", "Disposition et réception suivante", "مستردگی و بعدی وصولی", "নিষ্পত্তি ও পরবর্তী গ্রহণ"],
    wmScRecordDisposition: ["登记拒收处置", "Record Disposition", "Registrar Disposição", "Enregistrer la disposition", "کارروائی درج کریں", "নিষ্পত্তি নথিভুক্ত করুন"],
    wmScFollowup: ["后续收货", "Follow-up Receipt", "Recebimento Seguinte", "Réception suivante", "بعدی وصولی", "পরবর্তী প্রাপ্তি"],
    wmScReplacementSerials: ["补货正式SN", "Replacement Serials", "SNs de Substituição", "SN de remplacement", "تبدیلی SN", "প্রতিস্থাপন SN"],
    wmScAction: ["处置方式", "Action", "Ação", "Action", "کارروائی", "পদক্ষেপ"],
    wmScReference: ["凭证号", "Reference", "Referência", "Référence", "حوالہ نمبر", "রেফারেন্স"],
    wmScReason: ["原因", "Reason", "Motivo", "Motif", "وجہ", "কারণ"],
    wmScVendorBatch: ["供应商批次", "Vendor Batch", "Lote do fornecedor", "Lot fournisseur", "سپلائر بیچ", "সরবরাহকারী ব্যাচ"],
    wmScSnScope: ["关联 SN", "Linked SNs", "SNs vinculados", "SN liés", "منسلک SN", "সংযুক্ত SN"],
    wmScRemainingQty: ["待处置数量", "Remaining Qty", "Qtd. pendente", "Qté restante", "باقی مقدار", "অবশিষ্ট পরিমাণ"],
    wmScFollowupRemaining: ["后续可收数量", "Follow-up Qty", "Qtd. para receber", "Qté à réceptionner", "بعدی وصولی مقدار", "পরবর্তী গ্রহণযোগ্য পরিমাণ"],
    wmScActionRETURN: ["退货", "Return", "Devolver", "Retour", "واپسی", "ফেরত"],
    wmScActionREWORK: ["返工", "Rework", "Retrabalho", "Retouche", "دوبارہ کام", "পুনরায় কাজ"],
    wmScActionREPLACEMENT: ["补货", "Replacement", "Substituição", "Remplacement", "تبدیلی", "প্রতিস্থাপন"],
    wmScActionREINSPECT: ["复检", "Re-inspect", "Reinspeção", "Réinspection", "دوبارہ معائنہ", "পুনরায় পরীক্ষা"],
    wmScDispositionSaved: ["处置已登记", "Disposition recorded", "Disposição registrada", "Disposition enregistrée", "کارروائی درج ہو گئی", "নিষ্পত্তি নথিভুক্ত"],
    wmScFollowupSaved: ["后续收货单已创建", "Follow-up receive created", "Recebimento seguinte criado", "Réception suivante créée", "بعدی رسید بن گئی", "পরবর্তী প্রাপ্তি তৈরি"],
    wmScSerials: ["单件 SN", "Unit SN", "SN unitário", "SN unitaire", "انفرادی SN", "একক SN"],
    wmScSerialsTitle: ["严格单件 SN 扫码与冻结", "Strict Unit SN Scan & Freeze", "Leitura e congelamento de SN unitário", "Scan et gel SN unitaire", "انفرادی SN اسکین و فریز", "একক SN স্ক্যান ও ফ্রিজ"],
    wmScScan: ["扫码解析", "Resolve Scan", "Resolver Leitura", "Résoudre le scan", "اسکین جانچیں", "স্ক্যান যাচাই"],
    wmScFreeze: ["冻结保存", "Freeze & Save", "Congelar e Salvar", "Geler et enregistrer", "فریز و محفوظ", "ফ্রিজ ও সংরক্ষণ"],
    wmScSnCode: ["SN 编码", "SN Code", "Código SN", "Code SN", "SN کوڈ", "SN কোড"],
    wmScSnItems: ["已选 SN 明细", "Selected SN Items", "Itens SN selecionados", "SN sélectionnés", "منتخب SN تفصیل", "নির্বাচিত SN তালিকা"],
    wmScSnFrozen: ["SN 已冻结", "SN frozen", "SN congelado", "SN gelé", "SN منجمد", "SN ফ্রিজ হয়েছে"],
    wmScSnScanPrompt: ["输入 SN 编码并解析", "Enter an SN code to resolve", "Informe um código SN para resolver", "Saisissez un code SN", "SN کوڈ درج کریں", "SN কোড লিখুন"],
    wmScNoReplacementSerials: ["无补货正式 SN", "No replacement serials", "Sem SNs de substituição", "Aucun SN de remplacement", "کوئی تبدیلی SN نہیں", "কোনো প্রতিস্থাপন SN নেই"],
    wmScNoData: ["暂无数据", "No data", "Sem dados", "Aucune donnée", "کوئی ڈیٹا نہیں", "কোনো তথ্য নেই"],
    wmScNoPermission: ["无操作权限", "No permission", "Sem permissão", "Aucune permission", "اجازت نہیں", "অনুমতি নেই"],
    wmScSaved: ["已保存", "Saved", "Salvo", "Enregistré", "محفوظ", "সংরক্ষিত"]
  };
  (function () {
    var codes = ["zh", "en", "pt", "fr", "ur", "bn"];
    var dict = { zh: {}, en: {}, pt: {}, fr: {}, ur: {}, bn: {} };
    Object.keys(WM8_TEXTS).forEach(function (key) {
      codes.forEach(function (code, idx) { dict[code][key] = WM8_TEXTS[key][idx]; });
    });
    if (i18n.extend) i18n.extend(dict);
  })();

  function fmtQty(value) {
    if (value === null || value === undefined || value === "") return "";
    var s = String(value);
    if (s.indexOf(".") >= 0) s = s.replace(/0+$/, "").replace(/\.$/, "");
    return s;
  }

  function statusLabel(status) {
    var key = "wmScStatus" + String(status || "");
    var text = t(key);
    return text && text !== key ? text : String(status || "");
  }

  function iqcLabel(status) {
    if (!status) return "";
    var key = "wmScIqc" + String(status);
    var text = t(key);
    return text && text !== key ? text : String(status);
  }

  function actionLabel(action) {
    var key = "wmScAction" + String(action || "");
    var text = t(key);
    return text && text !== key ? text : String(action || "");
  }

  function field(label, control, opts) {
    opts = opts || {};
    return '<label class="field-row' + (opts.full ? " field-row--full" : "") + '">' +
      '<span class="field-label">' + esc(label) + (opts.required ? ' <span class="req">*</span>' : "") + "</span>" +
      control + "</label>";
  }

  function detailGrid(pairs) {
    return '<div class="detail-grid">' + pairs.map(function (p) {
      return '<div class="detail-item"><span class="detail-label">' + esc(p[0]) +
        '</span><span class="detail-value' + (p[2] ? " mono" : "") + '">' + esc(p[1] === null || p[1] === undefined || p[1] === "" ? "—" : p[1]) + "</span></div>";
    }).join("") + "</div>";
  }

  function wmOpenSubcontractFlow(row, reload) {
    row = row || {};
    var scId = String(row.subcontract_id || "");
    var targetWh = row.target_warehouse_id;
    var issueToolbar = canIssue()
      ? '<span class="toolbar-group" style="margin-inline-start:auto">' +
          '<button type="button" class="btn" id="wm-sc-issue-custom">' + esc(t("wmScCustomIssue")) + "</button>" +
          '<button type="button" class="btn btn--primary" id="wm-sc-issue-create">' + esc(t("wmScCreateIssue")) + "</button>" +
        "</span>"
      : "";
    var receiveToolbar = canReceive()
      ? '<span class="toolbar-group" style="margin-inline-start:auto">' +
          '<input class="input input--num" id="wm-sc-rec-qty" style="width:110px" inputmode="decimal" placeholder="' + esc(t("wmScReceiveQty")) + '" value="1">' +
          '<select class="select" id="wm-sc-rec-loc" style="max-width:220px"></select>' +
          '<button type="button" class="btn btn--primary" id="wm-sc-receive-create">' + esc(t("wmScCreateReceive")) + "</button>" +
        "</span>"
      : "";
    var bodyHtml =
      '<p class="panel-note mono">' + esc(row.subcontract_no || "") + " · " + esc(row.material_name || "") + " · " +
        esc(t("colPlannedQty")) + " " + esc(fmtQty(row.planned_qty)) + "</p>" +
      '<section class="panel" style="margin-top:10px">' +
        '<div class="toolbar"><strong>' + esc(t("wmScIssueSection")) + "</strong>" + issueToolbar + "</div>" +
        '<div class="table-wrap" id="wm-sc-issues"></div>' +
      "</section>" +
      '<section class="panel">' +
        '<div class="toolbar"><strong>' + esc(t("wmScReceiveSection")) + "</strong>" + receiveToolbar + "</div>" +
        '<div class="table-wrap" id="wm-sc-receives"></div>' +
      "</section>" +
      '<p class="modal-error" id="wm-sc-error"></p>';

    var h = root.openModal({
      title: t("wmScFlowTitle"),
      size: "xl",
      body: bodyHtml,
      footer: [{ label: t("close"), onClick: function (handle) { handle.close(); } }],
    });
    var errorEl = h.body.querySelector("#wm-sc-error");
    var issuesEl = h.body.querySelector("#wm-sc-issues");
    var receivesEl = h.body.querySelector("#wm-sc-receives");
    var qtyInput = h.body.querySelector("#wm-sc-rec-qty");
    var locSelect = h.body.querySelector("#wm-sc-rec-loc");
    var issueCreateBtn = h.body.querySelector("#wm-sc-issue-create");
    var customIssueBtn = h.body.querySelector("#wm-sc-issue-custom");
    var receiveCreateBtn = h.body.querySelector("#wm-sc-receive-create");

    function fail(error) {
      errorEl.textContent = (error && error.message) || String(error || "");
    }

    async function rootReload() {
      if (reload) await reload();
    }

    async function loadLocations() {
      if (!locSelect || !targetWh) return;
      locSelect.innerHTML = '<option value="">' + esc(t("wmScReceiveLocation")) + "</option>";
      try {
        var body = await api("GET", "/api/v1/erp/wm/sc-receive/locations/" + encodeURIComponent(String(targetWh)));
        var locs = (body && body.data) || [];
        locSelect.innerHTML = '<option value="">' + esc(t("wmScReceiveLocation")) + "</option>" +
          locs.map(function (l) {
            return '<option value="' + esc(String(l.location_id)) + '">' + esc((l.location_code || "") + " " + (l.location_name || "")) + "</option>";
          }).join("");
      } catch (error) {
        // 无库位权限或无可用库位时保持空选项
      }
    }

    async function refreshAll() {
      await loadIssues();
      await loadReceives();
      await rootReload();
    }

    function openIssueDetail(issueId) {
      api("GET", "/api/v1/erp/wm/sc-issue/" + encodeURIComponent(issueId)).then(function (body) {
        var d = (body && body.data) || {};
        var issue = d.issue || {};
        var lines = d.lines || [];
        var linesHtml = '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterialCode")) +
          '</th><th>' + esc(t("colMaterialName")) + '</th><th class="num">' + esc(t("wmScIssueQtyLabel")) +
          '</th><th>' + esc(t("wmScAllocJson")) + '</th></tr></thead><tbody>' +
          (lines.length ? lines.map(function (l) {
            return "<tr><td class=\"mono\">" + esc(l.material_code || "") + "</td><td>" + esc(l.material_name || "") +
              '</td><td class="num">' + esc(fmtQty(l.issue_qty)) + '</td><td class="mono">' + esc(l.alloc_json || "—") + "</td></tr>";
          }).join("") : '<tr><td colspan="4" class="empty">' + esc(t("wmScNoData")) + "</td></tr>") +
          "</tbody></table></div>";
        root.openModal({
          title: t("wmScIssueDetailTitle"),
          size: "lg",
          body: detailGrid([
            [t("wmScColNo"), issue.issue_no, true],
            [t("wmScColStatus"), statusLabel(issue.status)],
            [t("wmScColQty"), fmtQty(issue.total_qty)],
            [t("wmScColDate"), String(issue.issue_date || "").slice(0, 10)],
            [t("colRemark"), issue.remark],
          ]) + '<h4 style="margin:12px 0 6px">' + esc(t("wmScSnItems")) + "</h4>" + linesHtml,
          footer: [{ label: t("close"), onClick: function (dh) { dh.close(); } }],
        });
      }).catch(fail);
    }

    function openCustomIssue() {
      api("GET", "/api/v1/erp/wm/sc-issue/suggest/" + encodeURIComponent(scId)).then(function (body) {
        var suggestions = ((body && body.data) || []).filter(function (x) { return Number(x.remaining_qty) > 0; });
        if (!suggestions.length) {
          root.toast(t("wmScNoSuggestion"), "info");
          return;
        }
        var rowsHtml = suggestions.map(function (x, idx) {
          return '<div class="panel" style="padding:8px;margin-bottom:8px">' +
            '<div class="panel-note">' + esc((x.material_code || "") + " " + (x.material_name || "")) +
            " · " + esc(t("wmScRemainingQty")) + ": " + esc(fmtQty(x.remaining_qty)) + "</div>" +
            '<div class="form-grid" style="margin-top:6px">' +
            field(t("wmScIssueQtyLabel"), '<input class="input input--num" data-custom-qty="' + idx + '" inputmode="decimal" value="' + esc(fmtQty(x.remaining_qty)) + '">', { required: true }) +
            field(t("wmScAllocJson"), '<input class="input mono" data-custom-alloc="' + idx + '" placeholder="' + esc(t("wmScAllocHint")) + '">', { full: true }) +
            "</div></div>";
        }).join("");
        root.openModal({
          title: t("wmScCustomIssueTitle"),
          size: "lg",
          body: rowsHtml + '<p class="panel-note">' + esc(t("wmScAllocHint")) + '</p><p class="modal-error" id="wm-sc-custom-error"></p>',
          footer: [
            { label: t("cancel"), onClick: function (dh) { dh.close(); } },
            {
              label: t("save"), kind: "primary", id: "wm-sc-custom-save",
              onClick: async function (dh, btn) {
                var errEl = dh.body.querySelector("#wm-sc-custom-error");
                errEl.textContent = "";
                var lines = [];
                suggestions.forEach(function (x, idx) {
                  var q = Number(String(dh.body.querySelector('[data-custom-qty="' + idx + '"]').value || "").trim());
                  if (!(q > 0)) return;
                  var line = { bomLineId: x.bom_line_id, issueQty: q };
                  var alloc = String(dh.body.querySelector('[data-custom-alloc="' + idx + '"]').value || "").trim();
                  if (alloc) line.allocJson = alloc;
                  lines.push(line);
                });
                if (!lines.length) { errEl.textContent = t("wmScQtyRequired"); return; }
                btn.disabled = true;
                try {
                  await api("POST", "/api/v1/erp/wm/sc-issue", { subcontractId: scId, lines: lines });
                  root.toast(t("wmScIssueCreatedOk"), "success");
                  dh.close();
                  await refreshAll();
                } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
              },
            },
          ],
        });
      }).catch(fail);
    }

    function openReceiveDetail(receiveId) {
      api("GET", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(receiveId)).then(function (body) {
        var d = (body && body.data) || {};
        root.openModal({
          title: t("wmScReceiveDetailTitle"),
          size: "lg",
          body: detailGrid([
            [t("wmScColNo"), d.receive_no, true],
            [t("wmScColStatus"), statusLabel(d.status)],
            [t("wmScColQty"), fmtQty(d.received_qty)],
            [t("wmScColIqc"), iqcLabel(d.iqc_status)],
            [t("wmScVendorBatch"), d.vendor_batch_code, true],
            [t("wmScSnScope"), d.sn_scope],
            [t("colWarehouse"), d.target_warehouse_name],
            [t("colLocation"), d.location_code || d.target_location_id, true],
            [t("wmScReference"), d.qualified_iqc_no, true],
            [t("colRemark"), d.remark],
          ]),
          footer: [{ label: t("close"), onClick: function (dh) { dh.close(); } }],
        });
      }).catch(fail);
    }

    function openDispositions(receiveId) {
      function load() {
        return api("GET", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(receiveId) + "/dispositions");
      }
      function render(d) {
        var entries = d.entries || [];
        var entriesHtml = entries.map(function (e) {
          var sns = (e.serials || []).map(function (s) { return s.sn_code; }).join(", ");
          var flowHtml = (e.followups || []).map(function (f) {
            return esc(f.receive_no || "") + " · " + esc(fmtQty(f.quantity)) + " · " + esc(statusLabel(f.status));
          }).join("; ");
          var followupBtn = d.can_receive && e.action !== "RETURN" && Number(e.followup_remaining_qty) > 0
            ? '<button type="button" class="btn-link" data-open-followup="' + esc(String(e.disposition_id)) + '">' + esc(t("wmScFollowup")) + "</button>"
            : "";
          return '<div class="panel" style="padding:8px;margin-bottom:8px">' +
            "<div><strong>" + esc(actionLabel(e.action)) + "</strong> · " + esc(fmtQty(e.quantity)) +
            " · " + esc(t("wmScReference")) + ": " + esc(e.reference || "—") + "</div>" +
            '<div class="panel-note">' + esc(t("wmScReason")) + ": " + esc(e.reason || "—") +
            " · IQC: " + esc(e.iqc_no || "—") + " · NCR: " + esc(e.ncr_no || "—") +
            " · " + esc(t("wmScFollowupRemaining")) + ": " + esc(fmtQty(e.followup_remaining_qty)) +
            (sns ? " · SN: " + esc(sns) : "") + "</div>" +
            (flowHtml ? '<div class="panel-note mono">' + flowHtml + "</div>" : "") +
            (followupBtn ? '<div class="actions-cell">' + followupBtn + "</div>" : "") +
            "</div>";
        }).join("");
        var dh = root.openModal({
          title: t("wmScDispositionsTitle"),
          size: "xl",
          body: detailGrid([
            [t("wmScRemainingQty"), fmtQty(d.remaining_qty)],
            [t("wmScFollowupRemaining"), fmtQty(d.order_remaining_qty)],
          ]) +
          '<div class="toolbar" style="margin:10px 0">' +
            (d.can_record ? '<button type="button" class="btn btn--primary" id="wm-sc-record-disp">' + esc(t("wmScRecordDisposition")) + "</button>" : "") +
            '<button type="button" class="btn" id="wm-sc-repl-sns">' + esc(t("wmScReplacementSerials")) + "</button>" +
          "</div>" +
          '<div id="wm-sc-disp-entries">' + (entriesHtml || '<div class="empty">' + esc(t("wmScNoData")) + "</div>") + "</div>" +
          '<p class="modal-error" id="wm-sc-disp-error"></p>',
          footer: [{ label: t("close"), onClick: function (handle) { handle.close(); } }],
        });
        var errEl = dh.body.querySelector("#wm-sc-disp-error");
        function dispFail(error) { errEl.textContent = (error && error.message) || String(error || ""); }
        function openRecord() {
          var sns = d.available_serials || [];
          var snHtml = sns.length
            ? sns.map(function (s, i) {
                return '<label style="display:inline-block;margin:2px 8px 2px 0"><input type="checkbox" data-disp-sn="' + esc(String(s.identity_id)) + '" value="' + esc(String(s.identity_id)) + '"> ' + esc(s.sn_code) + "</label>";
              }).join("")
            : '<span class="panel-note">—</span>';
          root.openModal({
            title: t("wmScRecordDisposition"),
            size: "lg",
            body: '<div class="form-grid">' +
              field(t("wmScAction"), '<select class="select" id="wm-sc-disp-action">' +
                ["RETURN", "REWORK", "REPLACEMENT", "REINSPECT"].map(function (a) {
                  return '<option value="' + a + '">' + esc(actionLabel(a)) + "</option>";
                }).join("") + "</select>", { required: true }) +
              field(t("wmScColQty"), '<input class="input input--num" id="wm-sc-disp-qty" inputmode="decimal" value="' + esc(fmtQty(d.remaining_qty)) + '">', { required: true }) +
              field(t("wmScReference"), '<input class="input" id="wm-sc-disp-ref" maxlength="80">', { required: true }) +
              field(t("wmScReason"), '<input class="input" id="wm-sc-disp-reason" maxlength="500">', { full: true, required: true }) +
              field(t("wmScSnScope"), '<div id="wm-sc-disp-sns">' + snHtml + "</div>", { full: true }) +
              '</div><p class="modal-error" id="wm-sc-disp-save-error"></p>',
            footer: [
              { label: t("cancel"), onClick: function (rh) { rh.close(); } },
              {
                label: t("save"), kind: "primary", id: "wm-sc-disp-save",
                onClick: async function (rh, btn) {
                  var err = rh.body.querySelector("#wm-sc-disp-save-error");
                  err.textContent = "";
                  var payload = {
                    action: rh.body.querySelector("#wm-sc-disp-action").value,
                    quantity: rh.body.querySelector("#wm-sc-disp-qty").value.trim(),
                    reference: rh.body.querySelector("#wm-sc-disp-ref").value.trim(),
                    reason: rh.body.querySelector("#wm-sc-disp-reason").value.trim(),
                    identityIds: Array.prototype.map.call(rh.body.querySelectorAll("[data-disp-sn]:checked"), function (el) { return el.getAttribute("data-disp-sn"); }),
                  };
                  if (!(Number(payload.quantity) > 0) || !payload.reference || !payload.reason) { err.textContent = t("billRequired"); return; }
                  btn.disabled = true;
                  try {
                    await api("POST", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(receiveId) + "/dispositions", payload);
                    root.toast(t("wmScDispositionSaved"), "success");
                    rh.close();
                    var next = await load();
                    dh.close();
                    render(next.data || {});
                    await loadReceives();
                  } catch (error) { err.textContent = error.message; } finally { btn.disabled = false; }
                },
              },
            ],
          });
        }
        function openFollowup(entry) {
          var isReinspect = entry.action === "REINSPECT";
          root.openModal({
            title: t("wmScFollowup") + " · " + actionLabel(entry.action),
            size: "lg",
            body: '<div class="form-grid">' +
              field(t("wmScColQty"), '<input class="input input--num" id="wm-sc-fu-qty" inputmode="decimal" value="' + esc(fmtQty(entry.followup_remaining_qty)) + '">', { required: true }) +
              field(t("wmScReference"), '<input class="input" id="wm-sc-fu-ref" maxlength="80">', { required: true }) +
              (isReinspect ? "" : field(t("wmScVendorBatch"), '<input class="input" id="wm-sc-fu-batch" maxlength="64">', { required: true })) +
              '</div><p class="modal-error" id="wm-sc-fu-error"></p>',
            footer: [
              { label: t("cancel"), onClick: function (rh) { rh.close(); } },
              {
                label: t("save"), kind: "primary", id: "wm-sc-fu-save",
                onClick: async function (rh, btn) {
                  var err = rh.body.querySelector("#wm-sc-fu-error");
                  err.textContent = "";
                  var payload = {
                    quantity: rh.body.querySelector("#wm-sc-fu-qty").value.trim(),
                    reference: rh.body.querySelector("#wm-sc-fu-ref").value.trim(),
                  };
                  var batchEl = rh.body.querySelector("#wm-sc-fu-batch");
                  if (batchEl) payload.vendor_batch_code = batchEl.value.trim();
                  if (!(Number(payload.quantity) > 0) || !payload.reference) { err.textContent = t("billRequired"); return; }
                  btn.disabled = true;
                  try {
                    await api("POST", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(receiveId) +
                      "/dispositions/" + encodeURIComponent(String(entry.disposition_id)) + "/receipts", payload);
                    root.toast(t("wmScFollowupSaved"), "success");
                    rh.close();
                    var next = await load();
                    dh.close();
                    render(next.data || {});
                    await refreshAll();
                  } catch (error) { err.textContent = error.message; } finally { btn.disabled = false; }
                },
              },
            ],
          });
        }
        var recBtn = dh.body.querySelector("#wm-sc-record-disp");
        if (recBtn) recBtn.addEventListener("click", openRecord);
        dh.body.querySelector("#wm-sc-repl-sns").addEventListener("click", async function () {
          try {
            var body = await api("GET", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(receiveId) + "/replacement-serials");
            var sns = (body && body.data) || [];
            var text = sns.length ? sns.map(function (s) { return s.sn_code; }).join(", ") : t("wmScNoReplacementSerials");
            root.openModal({
              title: t("wmScReplacementSerials"),
              body: '<p class="mono">' + esc(text) + "</p>",
              footer: [{ label: t("close"), onClick: function (rh) { rh.close(); } }],
            });
          } catch (error) { dispFail(error); }
        });
        Array.prototype.forEach.call(dh.body.querySelectorAll("[data-open-followup]"), function (btn) {
          btn.addEventListener("click", function () {
            var id = String(btn.getAttribute("data-open-followup"));
            var entry = entries.filter(function (e) { return String(e.disposition_id) === id; })[0];
            if (entry) openFollowup(entry);
          });
        });
      }
      load().then(function (body) { render((body && body.data) || {}); }).catch(fail);
    }

    function openSerials(receiveId) {
      api("GET", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(receiveId) + "/serials").then(function (body) {
        var view = (body && body.data) || {};
        var items = (view.sn_items || []).map(function (i) {
          return { identity_id: String(i.identity_id || i.local_sn_id || ""), sn_code: i.sn_code || i.canonical_sn_code || "", batch_code: i.batch_code || "" };
        });
        var dh = root.openModal({
          title: t("wmScSerialsTitle"),
          size: "xl",
          body: detailGrid([
            [t("wmScColStatus"), view.selection_status || "—"],
            ["Revision", view.detail_revision || "—"],
          ]) +
          '<div class="toolbar" style="margin:10px 0">' +
            '<input class="input mono" id="wm-sc-sn-scan" style="min-width:240px" placeholder="' + esc(t("wmScSnScanPrompt")) + '">' +
            '<button type="button" class="btn" id="wm-sc-sn-resolve">' + esc(t("wmScScan")) + "</button>" +
            '<button type="button" class="btn btn--primary" id="wm-sc-sn-freeze" style="margin-inline-start:auto">' + esc(t("wmScFreeze")) + "</button>" +
          "</div>" +
          '<h4>' + esc(t("wmScSnItems")) + ' (<span id="wm-sc-sn-count">' + items.length + "</span>)</h4>" +
          '<div class="table-wrap"><table><thead><tr><th>' + esc(t("wmScSnCode")) + "</th><th>" + esc(t("colBatchCode")) +
          '</th><th>ID</th></tr></thead><tbody id="wm-sc-sn-rows"></tbody></table></div>' +
          '<p class="modal-error" id="wm-sc-sn-error"></p>',
          footer: [{ label: t("close"), onClick: function (handle) { handle.close(); } }],
        });
        var errEl = dh.body.querySelector("#wm-sc-sn-error");
        function renderItems() {
          dh.body.querySelector("#wm-sc-sn-count").textContent = String(items.length);
          dh.body.querySelector("#wm-sc-sn-rows").innerHTML = items.length
            ? items.map(function (i) {
                return "<tr><td class=\"mono\">" + esc(i.sn_code) + "</td><td>" + esc(i.batch_code || "—") +
                  '</td><td class="mono">' + esc(i.identity_id) + "</td></tr>";
              }).join("")
            : '<tr><td colspan="3" class="empty">' + esc(t("wmScNoData")) + "</td></tr>";
        }
        renderItems();
        dh.body.querySelector("#wm-sc-sn-resolve").addEventListener("click", async function () {
          errEl.textContent = "";
          var snCode = dh.body.querySelector("#wm-sc-sn-scan").value.trim();
          if (!snCode) { errEl.textContent = t("wmScSnScanPrompt"); return; }
          try {
            var res = await api("GET", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(receiveId) + "/serials?sn_code=" + encodeURIComponent(snCode));
            var sn = (res && res.data) || {};
            var id = String(sn.identity_id || "");
            if (!items.some(function (i) { return i.identity_id === id; })) {
              items.push({ identity_id: id, sn_code: sn.sn_code || snCode, batch_code: sn.batch_code || "" });
              renderItems();
            }
            dh.body.querySelector("#wm-sc-sn-scan").value = "";
          } catch (error) { errEl.textContent = error.message; }
        });
        dh.body.querySelector("#wm-sc-sn-freeze").addEventListener("click", async function (ev) {
          errEl.textContent = "";
          if (!items.length) { errEl.textContent = t("wmScNoData"); return; }
          ev.target.disabled = true;
          try {
            await api("PUT", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(receiveId) + "/serials", {
              identityIds: items.map(function (i) { return i.identity_id; }),
            });
            root.toast(t("wmScSnFrozen"), "success");
            dh.close();
            await loadReceives();
          } catch (error) { errEl.textContent = error.message; } finally { ev.target.disabled = false; }
        });
      }).catch(fail);
    }

    function renderIssues(rows) {
      if (!rows.length) {
        issuesEl.innerHTML = '<div class="empty" style="padding:14px">' + esc(t("wmScNoIssues")) + "</div>";
        return;
      }
      var html = '<table><thead><tr><th>' + esc(t("wmScColNo")) + "</th><th>" + esc(t("wmScColStatus")) + "</th><th class=\"num\">" +
        esc(t("wmScColQty")) + "</th><th>" + esc(t("wmScColDate")) + "</th><th>" + esc(t("wmScColActions")) + "</th></tr></thead><tbody>";
      rows.forEach(function (r) {
        var id = String(r.issue_id);
        var draft = r.status === "DRAFT";
        var actions = "";
        if (canRead()) actions += '<button type="button" class="btn-link" data-issue-detail="' + esc(id) + '">' + esc(t("wmScDetail")) + "</button>";
        if (canIssue() && draft) {
          actions += '<button type="button" class="btn-link" data-issue-post="' + esc(id) + '">' + esc(t("wmScPost")) + "</button>" +
            '<button type="button" class="btn-link btn-link--danger" data-issue-delete="' + esc(id) + '">' + esc(t("wmScDelete")) + "</button>";
        }
        html += "<tr><td class=\"mono\">" + esc(r.issue_no || "") + "</td><td><span class=\"tag tag--" + (draft ? "muted" : "ok") + "\">" +
          esc(statusLabel(r.status)) + "</span></td><td class=\"num\">" + esc(fmtQty(r.total_qty)) + "</td><td>" +
          esc(String(r.issue_date || "").slice(0, 10)) + '</td><td class="actions-cell">' + actions + "</td></tr>";
      });
      issuesEl.innerHTML = html + "</tbody></table>";
      Array.prototype.forEach.call(issuesEl.querySelectorAll("[data-issue-detail]"), function (btn) {
        btn.addEventListener("click", function () { errorEl.textContent = ""; openIssueDetail(btn.getAttribute("data-issue-detail")); });
      });
      Array.prototype.forEach.call(issuesEl.querySelectorAll("[data-issue-post]"), function (btn) {
        btn.addEventListener("click", async function () {
          errorEl.textContent = "";
          try {
            await api("PUT", "/api/v1/erp/wm/sc-issue/post/" + encodeURIComponent(btn.getAttribute("data-issue-post")));
            root.toast(t("wmScPostedOk"), "success");
            await refreshAll();
          } catch (error) { fail(error); }
        });
      });
      Array.prototype.forEach.call(issuesEl.querySelectorAll("[data-issue-delete]"), function (btn) {
        btn.addEventListener("click", async function () {
          errorEl.textContent = "";
          if (!(await root.confirm(t("wmScConfirmDelete"), t("wmScDelete"), true))) return;
          try {
            await api("DELETE", "/api/v1/erp/wm/sc-issue/" + encodeURIComponent(btn.getAttribute("data-issue-delete")));
            root.toast(t("wmScDeletedOk"), "success");
            await refreshAll();
          } catch (error) { fail(error); }
        });
      });
    }

    function renderReceives(rows) {
      if (!rows.length) {
        receivesEl.innerHTML = '<div class="empty" style="padding:14px">' + esc(t("wmScNoReceives")) + "</div>";
        return;
      }
      var html = '<table><thead><tr><th>' + esc(t("wmScColNo")) + "</th><th>" + esc(t("wmScColStatus")) + "</th><th class=\"num\">" +
        esc(t("wmScColQty")) + "</th><th>" + esc(t("wmScColIqc")) + "</th><th>" + esc(t("wmScColActions")) + "</th></tr></thead><tbody>";
      rows.forEach(function (r) {
        var id = String(r.receive_id);
        var draft = r.status === "DRAFT";
        var actions = "";
        if (canRead()) actions += '<button type="button" class="btn-link" data-recv-detail="' + esc(id) + '">' + esc(t("wmScDetail")) + "</button>";
        if (canReceive()) {
          actions += '<button type="button" class="btn-link" data-recv-dispositions="' + esc(id) + '">' + esc(t("wmScDispositions")) + "</button>";
          actions += '<button type="button" class="btn-link" data-recv-serials="' + esc(id) + '">' + esc(t("wmScSerials")) + "</button>";
        }
        if (canReceive() && draft) {
          actions += '<button type="button" class="btn-link" data-recv-post="' + esc(id) + '">' + esc(t("wmScPost")) + "</button>";
          if (r.iqc_status && r.iqc_status !== "EXEMPT" && r.iqc_status !== "QUALIFIED") {
            actions += '<button type="button" class="btn-link" data-recv-iqc="' + esc(id) + '">' + esc(t("wmScEnsureIqc")) + "</button>";
          }
          actions += '<button type="button" class="btn-link btn-link--danger" data-recv-delete="' + esc(id) + '">' + esc(t("wmScDelete")) + "</button>";
        }
        html += "<tr><td class=\"mono\">" + esc(r.receive_no || "") + "</td><td><span class=\"tag tag--" + (draft ? "muted" : "ok") + "\">" +
          esc(statusLabel(r.status)) + "</span></td><td class=\"num\">" + esc(fmtQty(r.received_qty)) +
          '</td><td data-iqc-status="' + esc(String(r.iqc_status || "")) + '">' +
          esc(iqcLabel(r.iqc_status)) + '</td><td class="actions-cell">' + actions + "</td></tr>";
      });
      receivesEl.innerHTML = html + "</tbody></table>";
      Array.prototype.forEach.call(receivesEl.querySelectorAll("[data-recv-detail]"), function (btn) {
        btn.addEventListener("click", function () { errorEl.textContent = ""; openReceiveDetail(btn.getAttribute("data-recv-detail")); });
      });
      Array.prototype.forEach.call(receivesEl.querySelectorAll("[data-recv-dispositions]"), function (btn) {
        btn.addEventListener("click", function () { errorEl.textContent = ""; openDispositions(btn.getAttribute("data-recv-dispositions")); });
      });
      Array.prototype.forEach.call(receivesEl.querySelectorAll("[data-recv-serials]"), function (btn) {
        btn.addEventListener("click", function () { errorEl.textContent = ""; openSerials(btn.getAttribute("data-recv-serials")); });
      });
      Array.prototype.forEach.call(receivesEl.querySelectorAll("[data-recv-post]"), function (btn) {
        btn.addEventListener("click", async function () {
          errorEl.textContent = "";
          try {
            await api("PUT", "/api/v1/erp/wm/sc-receive/post/" + encodeURIComponent(btn.getAttribute("data-recv-post")), {});
            root.toast(t("wmScPostedOk"), "success");
            await refreshAll();
          } catch (error) { fail(error); }
        });
      });
      Array.prototype.forEach.call(receivesEl.querySelectorAll("[data-recv-iqc]"), function (btn) {
        btn.addEventListener("click", async function () {
          errorEl.textContent = "";
          try {
            await api("POST", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(btn.getAttribute("data-recv-iqc")) + "/iqc");
            root.toast(t("wmScIqcCreated"), "success");
            await loadReceives();
          } catch (error) { fail(error); }
        });
      });
      Array.prototype.forEach.call(receivesEl.querySelectorAll("[data-recv-delete]"), function (btn) {
        btn.addEventListener("click", async function () {
          errorEl.textContent = "";
          if (!(await root.confirm(t("wmScConfirmDelete"), t("wmScDelete"), true))) return;
          try {
            await api("DELETE", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(btn.getAttribute("data-recv-delete")));
            root.toast(t("wmScDeletedOk"), "success");
            await refreshAll();
          } catch (error) { fail(error); }
        });
      });
    }

    async function loadIssues() {
      if (!canRead()) { issuesEl.innerHTML = '<div class="empty" style="padding:14px">' + esc(t("wmScNoPermission")) + "</div>"; return; }
      var body = await api("GET", "/api/v1/erp/wm/sc-issue/list/" + encodeURIComponent(scId));
      renderIssues((body && body.data) || []);
    }

    async function loadReceives() {
      if (!canRead()) { receivesEl.innerHTML = '<div class="empty" style="padding:14px">' + esc(t("wmScNoPermission")) + "</div>"; return; }
      var body = await api("GET", "/api/v1/erp/wm/sc-receive/list/" + encodeURIComponent(scId));
      renderReceives((body && body.data) || []);
    }

    if (issueCreateBtn) issueCreateBtn.addEventListener("click", async function () {
      errorEl.textContent = "";
      try {
        var body = await api("GET", "/api/v1/erp/wm/sc-issue/suggest/" + encodeURIComponent(scId));
        var suggestions = (body && body.data) || [];
        var lines = suggestions.filter(function (x) { return Number(x.remaining_qty) > 0; }).map(function (x) {
          return { bomLineId: x.bom_line_id, issueQty: Number(x.remaining_qty) };
        });
        if (!lines.length) {
          root.toast(t("wmScNoSuggestion"), "info");
          return;
        }
        await api("POST", "/api/v1/erp/wm/sc-issue", { subcontractId: scId, lines: lines });
        root.toast(t("wmScIssueCreatedOk"), "success");
        await refreshAll();
      } catch (error) { fail(error); }
    });
    if (customIssueBtn) customIssueBtn.addEventListener("click", function () { errorEl.textContent = ""; openCustomIssue(); });
    if (receiveCreateBtn) receiveCreateBtn.addEventListener("click", async function () {
      errorEl.textContent = "";
      var qty = Number(String(qtyInput.value || "").trim());
      if (!qty || qty <= 0) {
        errorEl.textContent = t("wmScQtyRequired");
        return;
      }
      try {
        var payload = { subcontractId: scId, receivedQty: qty };
        // 19 位雪花库位 ID 超过 Number.MAX_SAFE_INTEGER，必须保持字符串直传
        if (locSelect.value) payload.targetLocationId = locSelect.value;
        await api("POST", "/api/v1/erp/wm/sc-receive", payload);
        root.toast(t("wmScReceiveCreated"), "success");
        await refreshAll();
      } catch (error) { fail(error); }
    });

    loadLocations();
    loadIssues().catch(fail);
    loadReceives().catch(fail);
    return h;
  }

  root.wmOpenSubcontractFlow = wmOpenSubcontractFlow;
})();
