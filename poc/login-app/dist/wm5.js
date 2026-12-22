(function () {
  "use strict";

  // Day 20 / Batch B-5：erp/wm 第五批 PDA 执行台（生产发料 / 生产退料 / 上料交接 / 库存移库 4 个标签页）
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var P = "/api/v1/app/pda/wm";

  var WM5_TEXTS = {
    wm5Title: ["PDA 执行台", "PDA Execution Workbench", "Bancada de Execução PDA", "Poste d'exécution PDA", "PDA ایگزیکیوشن ورک بینچ", "PDA নির্বাহন ওয়ার্কবেঞ্চ"],
    wm5Desc: ["移动端仓储执行：生产发料拣货与缺货完成、退料核销与完成、上料交接核销签收、库存移库下架/上架/撤销/执行。", "Mobile warehouse execution: production picking and shortage finish, return confirmation, handover sign, transfer takeoff/shelf/cancel/execute.", "Execução móvel: separação e falta, devolução, remessa, transferência.", "Exécution mobile : prélèvement et manque, retour, remise, transfert.", "موبائل گودام اجراء: پیداواری چنائی و کمی، واپسی، حوالگی، ٹرانسفر۔", "মোবাইল গুদাম নির্বাহন: উৎপাদন বাছাই ও ঘাটতি, ফেরত, হস্তান্তর, ট্রান্সফার।"],
    wm5TabIssue: ["生产发料", "Production Issue", "Emissão de Produção", "Émission de production", "پروڈکشن ایشو", "উৎপাদন ইস্যু"],
    wm5TabReturn: ["生产退料", "Material Return", "Devolução de Material", "Retour de matière", "مٹیریل واپسی", "উপাদান ফেরত"],
    wm5TabHandover: ["上料交接", "Material Handover", "Transferência de Material", "Remise de matière", "مٹیریل حوالگی", "উপাদান হস্তান্তর"],
    wm5TabTransfer: ["库存移库", "Stock Transfer", "Transferência de Estoque", "Transfert de stock", "اسٹاک ٹرانسفر", "স্টক ট্রান্সফার"],
    wm5Open: ["办理", "Open", "Abrir", "Ouvrir", "کھولیں", "খুলুন"],
    wm5Pick: ["拣货", "Pick", "Separar", "Prélever", "چنیں", "বাছাই"],
    wm5FinishIssue: ["完成发料", "Finish issue", "Concluir emissão", "Terminer l'émission", "ایشو مکمل", "ইস্যু সম্পন্ন"],
    wm5Confirm: ["核销", "Confirm", "Confirmar", "Confirmer", "تصدیق", "নিশ্চিত"],
    wm5FinishReturn: ["完成退料", "Finish return", "Concluir devolução", "Terminer le retour", "واپسی مکمل", "ফেরত সম্পন্ন"],
    wm5Sign: ["签收", "Sign", "Assinar", "Signer", "دستخط", "স্বাক্ষর"],
    wm5Takeoff: ["下架", "Take off", "Baixar", "Décharger", "اتاریں", "নামান"],
    wm5Shelf: ["上架执行", "Shelf & execute", "Armazenar e executar", "Ranger et exécuter", "شیلف اور اجراء", "শেল্ফ ও সম্পাদন"],
    wm5CancelTakeoff: ["撤销下架", "Cancel takeoff", "Cancelar baixa", "Annuler déchargement", "اتارنا منسوخ", "নামানো বাতিল"],
    wm5Execute: ["直接执行", "Execute", "Executar", "Exécuter", "براہ راست اجراء", "সরাসরি সম্পাদন"],
    wm5PickOk: ["拣货成功", "Picked", "Separado", "Prélevé", "چنائی مکمل", "বাছাই সম্পন্ন"],
    wm5ConfirmOk: ["核销成功", "Confirmed", "Confirmado", "Confirmé", "تصدیق مکمل", "নিশ্চিত হয়েছে"],
    wm5ReturnOk: ["退料完成", "Return finished", "Devolução concluída", "Retour terminé", "واپسی مکمل", "ফেরত সম্পন্ন"],
    wm5SignOk: ["交接签收完成", "Handover signed", "Remessa assinada", "Remise signée", "حوالگی دستخط مکمل", "হস্তান্তর স্বাক্ষরিত"],
    wm5TakeoffOk: ["下架成功", "Taken off", "Baixa concluída", "Déchargé", "اتارنا مکمل", "নামানো সম্পন্ন"],
    wm5ShelfOk: ["移库上架完成", "Transfer shelved", "Transferência armazenada", "Transfert rangé", "ٹرانسفر شیلف مکمل", "ট্রান্সফার শেল্ফ সম্পন্ন"],
    wm5CancelOk: ["已撤销下架", "Takeoff cancelled", "Baixa cancelada", "Déchargement annulé", "اتارنا منسوخ ہو گیا", "নামানো বাতিল হয়েছে"],
    wm5ExecuteOk: ["移库执行完成", "Transfer executed", "Transferência executada", "Transfert exécuté", "ٹرانسفر مکمل", "ট্রান্সফার সম্পন্ন"],
    wm5LocationCode: ["库位编码", "Location code", "Código do local", "Code emplacement", "لوکیشن کوڈ", "লোকেশন কোড"],
    wm5Qty: ["数量", "Qty", "Qtd.", "Qté", "مقدار", "পরিমাণ"],
    wm5PlanQty: ["计划量", "Plan qty", "Qtd. planejada", "Qté prévue", "منصوبہ مقدار", "পরিকল্পিত পরিমাণ"],
    wm5ActualQty: ["实绩量", "Actual qty", "Qtd. real", "Qté réelle", "حقیقی مقدار", "প্রকৃত পরিমাণ"],
    wm5QtyToPick: ["应领量", "To pick", "A separar", "À prélever", "چننے کی مقدار", "বাছাইযোগ্য"],
    wm5QtyPicked: ["已领量", "Picked", "Separado", "Prélevé", "چنی گئی", "বাছাইকৃত"],
    wm5LineStatus: ["行状态", "Line status", "Status da linha", "Statut ligne", "لائن حالت", "সারি অবস্থা"],
    wm5FromLoc: ["源库位", "From", "Origem", "Source", "ماخذ", "উৎস"],
    wm5ToLoc: ["目标库位", "To", "Destino", "Cible", "ہدف", "লক্ষ্য"],
    wm5TakeoffQty: ["已下架量", "Taken off qty", "Qtd. baixada", "Qté déchargée", "اتاری مقدار", "নামানো পরিমাণ"],
    wm5IssueDetail: ["PDA 发料", "PDA issue", "Emissão PDA", "Émission PDA", "PDA ایشو", "PDA ইস্যু"],
    wm5ReturnDetail: ["PDA 退料", "PDA return", "Devolução PDA", "Retour PDA", "PDA واپسی", "PDA ফেরত"],
    wm5HandoverDetail: ["PDA 交接", "PDA handover", "Remessa PDA", "Remise PDA", "PDA حوالگی", "PDA হস্তান্তর"],
    wm5TransferDetail: ["PDA 移库", "PDA transfer", "Transferência PDA", "Transfert PDA", "PDA ٹرانسفر", "PDA ট্রান্সফার"],
    wm5Progress: ["进度", "Progress", "Progresso", "Progression", "پیش رفت", "অগ্রগতি"],
    wm5TabSales: ["销售出库", "Sales Issue", "Saída de Venda", "Sortie de vente", "سیلز ایشو", "বিক্রয় ইস্যু"],
    wm5SalesDetail: ["PDA 销售出库", "PDA sales issue", "Saída PDA", "Sortie PDA", "PDA سیلز ایشو", "PDA বিক্রয় ইস্যু"],
    wm5Prepare: ["准备库位", "Prepare location", "Preparar local", "Préparer emplacement", "لوکیشن تیار کریں", "লোকেশন প্রস্তুত"],
    wm5Scan: ["扫码核对", "Scan check", "Conferir", "Vérifier scan", "اسکین جانچ", "স্ক্যান যাচাই"],
    wm5Complete: ["完成出库", "Complete issue", "Concluir saída", "Terminer sortie", "ایشو مکمل", "ইস্যু সম্পন্ন"],
    wm5PrepareOk: ["库位准备完成", "Location prepared", "Local preparado", "Emplacement préparé", "لوکیشن تیار ہو گئی", "লোকেশন প্রস্তুত"],
    wm5ScanOk: ["扫码核对成功", "Scan checked", "Conferência concluída", "Vérification effectuée", "اسکین جانچ مکمل", "স্ক্যান যাচাই সম্পন্ন"],
    wm5CompleteOk: ["销售出库完成", "Sales issue completed", "Saída concluída", "Sortie terminée", "سیلز ایشو مکمل", "বিক্রয় ইস্যু সম্পন্ন"],
    wm5CheckedQty: ["已核对量", "Checked qty", "Qtd. conferida", "Qté vérifiée", "جانچی مقدار", "যাচাইকৃত পরিমাণ"],
    wm5RemainingQty: ["待核对量", "Remaining qty", "Qtd. restante", "Qté restante", "باقی مقدار", "অবশিষ্ট পরিমাণ"]
  };
  (function () {
    var codes = ["zh", "en", "pt", "fr", "ur", "bn"];
    var dict = { zh: {}, en: {}, pt: {}, fr: {}, ur: {}, bn: {} };
    Object.keys(WM5_TEXTS).forEach(function (key) { codes.forEach(function (code, idx) { dict[code][key] = WM5_TEXTS[key][idx]; }); });
    if (i18n.extend) i18n.extend(dict);
  })();

  var TABS = [
    { key: "issue", titleKey: "wm5TabIssue", endpoint: "/issue/todo", detailTitle: "wm5IssueDetail" },
    { key: "return", titleKey: "wm5TabReturn", endpoint: "/return/todo", detailTitle: "wm5ReturnDetail" },
    { key: "handover", titleKey: "wm5TabHandover", endpoint: "/handover/todo", detailTitle: "wm5HandoverDetail" },
    { key: "transfer", titleKey: "wm5TabTransfer", endpoint: "/transfer/todo", detailTitle: "wm5TransferDetail" },
    { key: "sales", titleKey: "wm5TabSales", endpoint: "/sales-issue/todo", detailTitle: "wm5SalesDetail" }
  ];
  var activeTab = "issue";
  var states = { issue: { page: 1, keyword: "" }, return: { page: 1, keyword: "" }, handover: { page: 1, keyword: "" }, transfer: { page: 1, keyword: "" }, sales: { page: 1, keyword: "" } };
  var containerRef = null;

  function pageHead(title, desc) {
    return '<div class="page-head"><div><h1>' + esc(title) + "</h1><p>" + esc(desc) + "</p></div></div>";
  }
  function statusTag(status) {
    var text = status === null || status === undefined || status === "" ? "—" : String(status);
    var cls = "tag--info";
    if (/^(DRAFT|PENDING)$/.test(text)) cls = "tag--muted";
    else if (/^(COMPLETED|EXECUTED|TAKEN_OFF|SIGNED|ISSUED)$/.test(text)) cls = "tag--ok";
    else if (/^(PARTIAL|SHORT_CLOSED)$/.test(text)) cls = "tag--danger";
    return '<span class="tag ' + cls + '">' + esc(text) + "</span>";
  }
  function fmtQty(v) {
    var n = Number(v);
    if (!isFinite(n)) return "—";
    return String(parseFloat(n.toFixed(6)));
  }
  function detailItem(label, value) {
    return '<div class="detail-item"><span class="detail-label">' + esc(label) + '</span><span class="detail-value">' + value + "</span></div>";
  }
  function tabByKey(key) {
    for (var i = 0; i < TABS.length; i++) if (TABS[i].key === key) return TABS[i];
    return TABS[0];
  }
  async function reload() {
    if (containerRef) await renderAll(containerRef);
  }

  async function renderList(area) {
    var tab = activeTab;
    var meta = tabByKey(tab);
    var st = states[tab];
    var q = "?page=" + st.page + "&pageSize=10&keyword=" + encodeURIComponent(st.keyword);
    var body = await api("GET", P + meta.endpoint + q);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var size = Number(data.page_size) || 10;
    var pages = Math.max(1, Math.ceil(total / size));
    var rows = items.map(function (r0) {
      var r = r0;
      if (tab === "sales") {
        var lines = r0.lines || [];
        var done = lines.filter(function (l) { return Number(l.checkedQty || 0) >= Number(l.planQty || 0) && Number(l.planQty || 0) > 0; }).length;
        r = { id: r0.issueId, code: r0.issueCode, name: r0.issueName || "—", warehouseName: r0.warehouseName, date: "", status: r0.status, lineCount: lines.length, doneLineCount: done };
      }
      return "<tr>" +
        '<td class="mono">' + esc(r.code || "—") + "</td>" +
        "<td>" + esc(r.name || "—") + "</td>" +
        "<td>" + esc(r.warehouseName || "—") + "</td>" +
        '<td class="mono">' + esc(r.date ? String(r.date).slice(0, 10) : "—") + "</td>" +
        "<td>" + statusTag(r.status) + "</td>" +
        '<td class="num">' + esc((r.doneLineCount || 0) + " / " + (r.lineCount || 0)) + "</td>" +
        '<td class="actions-cell"><button type="button" class="btn-link pda-open" data-id="' + esc(String(r.id)) + '">' + esc(t("wm5Open")) + "</button></td></tr>";
    }).join("");
    area.innerHTML =
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="px-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(st.keyword) + '">' +
      '<button type="button" class="btn" id="px-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="px-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCode")) + "</th><th>" + esc(t("wm3ReceiveName")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" +
      esc(t("wmArrivalDate")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("wm5Progress")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" +
      '<div class="pager"><span>' + esc(t("totalRecords", { n: total })) + '</span><div class="pager-group">' +
      '<button type="button" class="btn btn--sm" id="px-prev"' + (st.page <= 1 ? " disabled" : "") + ">" + esc(t("prev")) + "</button>" +
      "<span>" + esc(t("pageInfo", { page: st.page, pages: pages })) + "</span>" +
      '<button type="button" class="btn btn--sm" id="px-next"' + (st.page >= pages ? " disabled" : "") + ">" + esc(t("next")) + "</button></div></div></section>";
    var search = area.querySelector("#px-search");
    var go = function () { st.keyword = search ? search.value.trim() : ""; st.page = 1; renderList(area); };
    area.querySelector("#px-search-btn").addEventListener("click", go);
    if (search) search.addEventListener("keydown", function (e) { if (e.key === "Enter") go(); });
    area.querySelector("#px-reset-btn").addEventListener("click", function () { st.keyword = ""; st.page = 1; renderList(area); });
    area.querySelector("#px-prev").addEventListener("click", function () { if (st.page > 1) { st.page -= 1; renderList(area); } });
    area.querySelector("#px-next").addEventListener("click", function () { if (st.page < pages) { st.page += 1; renderList(area); } });
    Array.prototype.forEach.call(area.querySelectorAll(".pda-open"), function (btn) {
      btn.addEventListener("click", function () { openDetail(meta, btn.getAttribute("data-id")); });
    });
  }

  async function renderAll(container) {
    containerRef = container;
    container.innerHTML = pageHead(t("wm5Title"), t("wm5Desc")) +
      '<div class="pda-tabs" style="display:flex;gap:8px;flex-wrap:wrap;margin-bottom:12px">' +
      TABS.map(function (tab) {
        return '<button type="button" class="btn pda-tab' + (tab.key === activeTab ? " btn--primary" : "") + '" data-tab="' + tab.key + '">' + esc(t(tab.titleKey)) + "</button>";
      }).join("") + '</div><div id="px-list"></div>';
    Array.prototype.forEach.call(container.querySelectorAll(".pda-tab"), function (btn) {
      btn.addEventListener("click", function () {
        activeTab = btn.getAttribute("data-tab");
        renderAll(container);
      });
    });
    await renderList(container.querySelector("#px-list"));
  }

  function showMsg(h, msg) {
    var el = h.body.querySelector("#px-msg");
    if (el) el.textContent = msg || "";
  }
  async function salesFetch(method, path, body, extraHeaders) {
    var url = root.apiBase + path;
    if (!/[?&]lang=/.test(url)) url += (url.indexOf("?") >= 0 ? "&" : "?") + "lang=" + encodeURIComponent(i18n.current());
    var headers = { "Content-Type": "application/json", "X-Locale": i18n.current(), Authorization: "Bearer " + root.state.token };
    Object.keys(extraHeaders || {}).forEach(function (k) { headers[k] = extraHeaders[k]; });
    var response = await fetch(url, { method: method, headers: headers, body: body !== undefined ? JSON.stringify(body) : undefined });
    var text = await response.text();
    var data = text ? JSON.parse(text) : null;
    if (!response.ok) throw new Error((data && (data.msg || data.error)) || ("HTTP " + response.status));
    return data;
  }

  function buildLinesHtml(tab, d) {
    var lines = d.lines || [];
    if (tab === "issue") {
      return '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterial")) + "</th><th>" + esc(t("wm5QtyToPick")) + "</th><th>" + esc(t("wm5QtyPicked")) + "</th><th>" + esc(t("wm5LineStatus")) + "</th><th>" + esc(t("wm5LocationCode")) + "</th><th>" + esc(t("wm5Qty")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
        lines.map(function (l) {
          var remain = Number(l.qtyToPick || 0) - Number(l.qtyPicked || 0);
          var canPick = l.lineStatus !== "ISSUED" && l.lineStatus !== "SHORT_CLOSED" && remain > 0;
          return '<tr class="px-line" data-line-id="' + esc(String(l.lineId)) + '"><td>' + esc(l.materialCode || "") + " " + esc(l.materialName || "") + '</td>' +
            '<td class="num">' + esc(fmtQty(l.qtyToPick || 0)) + '</td><td class="num">' + esc(fmtQty(l.qtyPicked || 0)) + "</td><td>" + statusTag(l.lineStatus) + "</td>" +
            '<td><input class="input px-loc" style="min-width:100px" value="' + esc(l.locationCode || "") + '" placeholder="' + esc(t("wm5LocationCode")) + '"></td>' +
            '<td><input class="input input--num px-qty" style="width:90px" value="' + esc(remain > 0 ? fmtQty(remain) : "") + '"></td>' +
            '<td>' + (canPick ? '<button type="button" class="btn btn--sm px-pick">' + esc(t("wm5Pick")) + "</button>" : "—") + "</td></tr>";
        }).join("") + "</tbody></table></div>";
    }
    if (tab === "return" || tab === "handover") {
      return '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterial")) + "</th><th>" + esc(t("wm5PlanQty")) + "</th><th>" + esc(t("wm5ActualQty")) + "</th><th>" +
        (tab === "handover" ? esc(t("wm5FromLoc")) + " → " + esc(t("wm5ToLoc")) : esc(t("colLocation"))) + "</th><th>" + esc(t("wm5Qty")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
        lines.map(function (l) {
          var remain = Number(l.planQty || 0) - Number(l.actualQty || 0);
          return '<tr class="px-line" data-line-id="' + esc(String(l.lineId)) + '"><td>' + esc(l.materialCode || "") + " " + esc(l.materialName || "") + '</td>' +
            '<td class="num">' + esc(fmtQty(l.planQty || 0)) + '</td><td class="num">' + esc(fmtQty(l.actualQty || 0)) + "</td>" +
            "<td class=\"mono\">" + (tab === "handover" ? esc((l.fromLocationCode || "—") + " → " + (l.toLocationCode || "—")) : esc(l.locationCode || "—")) + "</td>" +
            '<td><input class="input input--num px-qty" style="width:90px" value="' + esc(remain > 0 ? fmtQty(remain) : "") + '"></td>' +
            '<td>' + (remain > 0 ? '<button type="button" class="btn btn--sm px-confirm">' + esc(t("wm5Confirm")) + "</button>" : "—") + "</td></tr>";
        }).join("") + "</tbody></table></div>";
    }
    if (tab === "sales") {
      return '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterial")) + "</th><th>" + esc(t("wm5PlanQty")) + "</th><th>" + esc(t("wm5CheckedQty")) + "</th><th>" + esc(t("wm5RemainingQty")) + "</th><th>" + esc(t("wm5LocationCode")) + "</th><th>" + esc(t("wm5Qty")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
        lines.map(function (l) {
          var remain = Number(l.remainingCheckQty || 0);
          return '<tr class="px-line" data-line-id="' + esc(String(l.lineId)) + '" data-material="' + esc(l.materialCode || "") + '"><td>' + esc(l.materialCode || "") + " " + esc(l.materialName || "") + '</td>' +
            '<td class="num">' + esc(fmtQty(l.planQty || 0)) + '</td><td class="num">' + esc(fmtQty(l.checkedQty || 0)) + '</td><td class="num">' + esc(fmtQty(remain)) + "</td>" +
            '<td><input class="input px-loc" style="min-width:100px" value="' + esc(l.locationCode || "") + '" placeholder="' + esc(t("wm5LocationCode")) + '"></td>' +
            '<td><input class="input input--num px-qty" style="width:90px" value="' + esc(remain > 0 ? fmtQty(remain) : "") + '"></td>' +
            '<td><button type="button" class="btn btn--sm px-prepare">' + esc(t("wm5Prepare")) + '</button> ' + (remain > 0 ? '<button type="button" class="btn btn--sm px-scan">' + esc(t("wm5Scan")) + "</button>" : "—") + "</td></tr>";
        }).join("") + "</tbody></table></div>";
    }
    // transfer
    return '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterial")) + "</th><th>" + esc(t("wm5FromLoc")) + " → " + esc(t("wm5ToLoc")) + "</th><th>" + esc(t("wm5Qty")) + "</th><th>" + esc(t("wm5TakeoffQty")) + "</th><th>" + esc(t("wm5LocationCode")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      lines.map(function (l) {
        var taken = l.takeoffQty !== null && l.takeoffQty !== undefined;
        var canTake = !taken && (d.status === "APPROVED" || d.status === "TAKEN_OFF");
        return '<tr class="px-line" data-line-id="' + esc(String(l.lineId)) + '"><td>' + esc(l.materialCode || "") + " " + esc(l.materialName || "") + "</td>" +
          '<td class="mono">' + esc((l.fromLocationCode || "—") + " → " + (l.toLocationCode || "—")) + "</td>" +
          '<td class="num">' + esc(fmtQty(l.quantity || 0)) + '</td><td class="num">' + esc(taken ? fmtQty(l.takeoffQty) : "—") + "</td>" +
          '<td><input class="input px-loc" style="min-width:100px" value="' + esc(l.fromLocationCode || "") + '"' + (canTake ? "" : " disabled") + '></td>' +
          '<td>' + (canTake ? '<button type="button" class="btn btn--sm px-takeoff">' + esc(t("wm5Takeoff")) + "</button>" : "—") + "</td></tr>";
      }).join("") + "</tbody></table></div>";
  }

  async function openDetail(meta, id) {
    var detailKey = meta.key === "sales" ? "sales-issue" : meta.key;
    var body = await api("GET", P + "/" + detailKey + "/" + encodeURIComponent(id));
    var d = body.data || {};
    var footer = [];
    var extraHead = "";
    if (meta.key === "issue") {
      extraHead = detailItem(t("wm4WoId"), esc(d.woNo || "—")) + detailItem(t("colQuantity"), esc(fmtQty(0))) +
        detailItem(t("colWarehouse"), esc(d.warehouseName || "—")) + detailItem(t("colStatus"), statusTag(d.status));
      if (d.status === "CREATED" || d.status === "PARTIAL") {
        footer.push({ label: t("wm5FinishIssue"), kind: "primary", id: "px-finish", onClick: function (h, btn) { finishAction(h, btn, "POST", P + "/issue/" + d.issueId + "/finish", {}, "wm5FinishIssue", "wm5ReturnOk"); } });
      }
    } else if (meta.key === "return") {
      extraHead = detailItem(t("wmArrivalDate"), esc(d.returnDate || "—")) + detailItem(t("colWarehouse"), esc(d.warehouseName || "—")) + detailItem(t("colStatus"), statusTag(d.status)) + detailItem(t("wm4SourceDoc"), esc(d.sourceDoc || "—"));
      if (d.status === "DRAFT") {
        footer.push({ label: t("wm5FinishReturn"), kind: "primary", id: "px-finish", onClick: function (h, btn) { finishAction(h, btn, "POST", P + "/return/" + d.returnId + "/finish", {}, "wm5FinishReturn", "wm5ReturnOk"); } });
      }
    } else if (meta.key === "handover") {
      extraHead = detailItem(t("wm4WoId"), esc(d.woNo || "—")) + detailItem(t("colWarehouse"), esc(d.warehouseName || "—")) + detailItem(t("colStatus"), statusTag(d.status));
      if (d.status === "DRAFT") {
        footer.push({ label: t("wm5Sign"), kind: "primary", id: "px-finish", onClick: function (h, btn) { finishAction(h, btn, "POST", P + "/handover/" + d.handoverId + "/sign", {}, "wm5Sign", "wm5SignOk"); } });
      }
    } else if (meta.key === "sales") {
      extraHead = detailItem(t("colCode"), esc(d.issueCode || "—")) + detailItem(t("colWarehouse"), esc(d.warehouseName || "—")) + detailItem(t("colStatus"), statusTag(d.status)) + detailItem(t("wm5PlanQty"), esc((d.lines || []).length + " line(s)"));
      if (d.status === "CONFIRMED") {
        footer.push({ label: t("wm5Complete"), kind: "primary", id: "px-finish", onClick: function (h, btn) {
          showMsg(h, ""); btn.disabled = true;
          var cid = ("C" + Date.now().toString(36) + Math.floor(Math.random() * 100000000).toString(36)).slice(0, 36);
          salesFetch("POST", P + "/sales-issue/" + d.issueId + "/complete", { commandId: cid, protocolVersion: "1", planHash: d.planHash }, { "X-Idempotent-Key": cid }).then(function (res) {
            var data = res.data || {};
            if (!data.ok) { showMsg(h, data.message || data.rejectionCode || "error"); btn.disabled = false; return; }
            root.toast(t("wm5CompleteOk"), "success"); h.close(); reload();
          }).catch(function (error) { showMsg(h, error.message); btn.disabled = false; });
        } });
      }
    } else {
      extraHead = detailItem(t("wm4WoId"), esc((d.fromWarehouseName || "—") + " → " + (d.toWarehouseName || "—"))) + detailItem(t("colStatus"), statusTag(d.status));
      if (d.status === "APPROVED" || d.status === "TAKEN_OFF") {
        footer.push({ label: t("wm5CancelTakeoff"), id: "px-cancel", onClick: function (h, btn) { finishAction(h, btn, "PUT", P + "/transfer/" + d.transferId + "/takeoff/cancel", {}, "wm5CancelTakeoff", "wm5CancelOk"); } });
      }
      if (d.status === "TAKEN_OFF") {
        footer.push({ label: t("wm5Shelf"), kind: "primary", id: "px-shelf", onClick: function (h, btn) {
          var seen = {}; var codes = [];
          (d.lines || []).forEach(function (l) { if (l.toLocationCode && !seen[l.toLocationCode]) { seen[l.toLocationCode] = true; codes.push(l.toLocationCode); } });
          finishAction(h, btn, "PUT", P + "/transfer/" + d.transferId + "/shelf", { locationCodes: codes }, "wm5Shelf", "wm5ShelfOk");
        } });
      }
      if (d.status === "APPROVED") {
        footer.push({ label: t("wm5Execute"), kind: "primary", id: "px-exec", onClick: function (h, btn) { finishAction(h, btn, "POST", P + "/transfer/" + d.transferId + "/execute", {}, "wm5Execute", "wm5ExecuteOk"); } });
      }
    }
    footer.push({ label: t("close"), id: "px-close", onClick: function (h) { h.close(); } });
    var modal = root.openModal({
      title: t(meta.detailTitle) + " · " + (d.issueCode || d.returnNo || d.handoverNo || d.transferNo || ""), size: "lg",
      body: '<div class="detail-grid" style="margin-bottom:8px">' + extraHead + "</div>" +
        buildLinesHtml(meta.key, d) + '<p class="modal-error" id="px-msg"></p>',
      footer: footer,
    });
    async function afterOk(messageKey) {
      root.toast(t(messageKey), "success");
      modal.close();
      await reload();
    }
    function finishAction(h, btn, method, url, payload, _, okKey) {
      showMsg(h, "");
      btn.disabled = true;
      api(method, url, payload).then(function (res) {
        var data = res.data || {};
        if (!data.ok) { showMsg(h, data.message || "error"); btn.disabled = false; return; }
        afterOk(okKey);
      }).catch(function (error) { showMsg(h, error.message); btn.disabled = false; });
    }
    Array.prototype.forEach.call(modal.body.querySelectorAll(".px-line"), function (row) {
      var lineId = row.getAttribute("data-line-id");
      var qtyEl = row.querySelector(".px-qty");
      var locEl = row.querySelector(".px-loc");
      var pickBtn = row.querySelector(".px-pick");
      var confirmBtn = row.querySelector(".px-confirm");
      var takeoffBtn = row.querySelector(".px-takeoff");
      function run(btn, method, url, payload, okKey) {
        showMsg(modal, "");
        btn.disabled = true;
        api(method, url, payload).then(function (res) {
          var data = res.data || {};
          if (!data.ok) { showMsg(modal, data.message || "error"); btn.disabled = false; return; }
          root.toast(t(okKey), "success");
          modal.close();
          reload().then(function () { openDetail(meta, id); });
        }).catch(function (error) { showMsg(modal, error.message); btn.disabled = false; });
      }
      if (pickBtn) pickBtn.addEventListener("click", function () {
        run(pickBtn, "POST", P + "/issue/" + d.issueId + "/line/pick", { lineId: lineId, locationCode: locEl ? locEl.value.trim() : "", qty: qtyEl ? qtyEl.value.trim() : "" }, "wm5PickOk");
      });
      if (confirmBtn) confirmBtn.addEventListener("click", function () {
        var url = meta.key === "return" ? P + "/return/" + d.returnId + "/line/confirm" : P + "/handover/" + d.handoverId + "/line/confirm";
        run(confirmBtn, "POST", url, { lineId: lineId, qty: qtyEl ? qtyEl.value.trim() : "" }, "wm5ConfirmOk");
      });
      if (takeoffBtn) takeoffBtn.addEventListener("click", function () {
        run(takeoffBtn, "POST", P + "/transfer/" + d.transferId + "/line/takeoff", { lineId: lineId, locationCode: locEl ? locEl.value.trim() : "", qty: qtyEl ? qtyEl.value.trim() : d.lines.filter(function (x) { return String(x.lineId) === lineId; })[0].quantity }, "wm5TakeoffOk");
      });
      var prepareBtn = row.querySelector(".px-prepare");
      var scanBtn = row.querySelector(".px-scan");
      if (prepareBtn) prepareBtn.addEventListener("click", function () {
        showMsg(modal, ""); prepareBtn.disabled = true;
        salesFetch("PUT", P + "/sales-issue/" + d.issueId + "/lines/" + lineId + "/location", { locationCode: locEl ? locEl.value.trim() : "" }, {}).then(function () {
          root.toast(t("wm5PrepareOk"), "success"); modal.close(); reload().then(function () { openDetail(meta, id); });
        }).catch(function (error) { showMsg(modal, error.message); prepareBtn.disabled = false; });
      });
      if (scanBtn) scanBtn.addEventListener("click", function () {
        showMsg(modal, ""); scanBtn.disabled = true;
        var cid = ("S" + Date.now().toString(36) + Math.floor(Math.random() * 100000000).toString(36)).slice(0, 36);
        var materialCode = row.getAttribute("data-material") || "";
        salesFetch("POST", P + "/sales-issue/" + d.issueId + "/scan", { commandId: cid, protocolVersion: "1", lineId: lineId, rawMaterialCode: materialCode, locationCode: locEl ? locEl.value.trim() : "", qty: qtyEl ? qtyEl.value.trim() : "", planHash: d.planHash }, { "X-Idempotent-Key": cid }).then(function (res) {
          var data = res.data || {};
          if (!data.ok) { showMsg(modal, data.message || data.rejectionCode || "error"); scanBtn.disabled = false; return; }
          root.toast(t("wm5ScanOk"), "success"); modal.close(); reload().then(function () { openDetail(meta, id); });
        }).catch(function (error) { showMsg(modal, error.message); scanBtn.disabled = false; });
      });
    });
  }

  root.registerPage("erp/wm_pda_exec/index", renderAll);
})();
