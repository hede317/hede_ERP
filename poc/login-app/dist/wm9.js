(function () {
  "use strict";

  // Day 23 / Batch B-9：认证仓库工作流工作台（对应原版 CertifiedWarehouseWorkflowDialog.vue）。
  // 复用 /erp/wm/arrivalnotice/certified 与 /erp/wm/receive/certified 17 个原版路径接口。
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var can = function (perm) { return root.can ? root.can(perm) : true; };

  var WM9_TEXTS = {
    wmCertWorkbench: ["认证工作台", "Certified Workbench", "Bancada Certificada", "Atelier certifié", "تصدیقی ورک بینچ", "প্রত্যয়িত ওয়ার্কবেঞ্চ"],
    wmCertWorkbenchTitle: ["认证到货与收货工作流", "Certified Arrival & Receipt Workflow", "Fluxo certificado de chegada e recebimento", "Flux certifié arrivée & réception", "تصدیقی آمدن اور وصولی ورک فلو", "প্রত্যয়িত আগমন ও গ্রহণ কর্মপ্রবাহ"],
    wmCertArrivalDomain: ["认证到货通知", "Certified Arrival", "Aviso certificado", "Avis certifié", "تصدیقی اطلاعنامہ", "প্রত্যয়িত আগমন"],
    wmCertReceiveDomain: ["认证收货", "Certified Receive", "Recebimento certificado", "Réception certifiée", "تصدیقی وصولی", "প্রত্যয়িত গ্রহণ"],
    wmCertContext: ["工作流上下文", "Workflow Context", "Contexto do fluxo", "Contexte du flux", "ورک فلو سیاق", "কর্মপ্রবাহ প্রসঙ্গ"],
    wmCertOrders: ["可认证采购订单", "Certifiable Purchase Orders", "Pedidos certificáveis", "Commandes certifiables", "تصدیقی خرید آرڈر", "প্রত্যয়িত ক্রয় অর্ডার"],
    wmCertDetail: ["工作流明细", "Workflow Detail", "Detalhe do fluxo", "Détail du flux", "ورک فلو تفصیل", "কর্মপ্রবাহ বিবরণ"],
    wmCertKeyword: ["订单号 / 供应商", "Order / Vendor", "Pedido / Fornecedor", "Commande / Fournisseur", "آرڈر / سپلائر", "অর্ডার / সরবরাহকারী"],
    wmCertSearch: ["查询", "Search", "Buscar", "Rechercher", "تلاش کریں", "অনুসন্ধান"],
    wmCertDocId: ["单据 ID", "Document ID", "ID do documento", "ID du document", "دستاویز آئی ڈی", "নথি আইডি"],
    wmCertLoad: ["加载明细", "Load Detail", "Carregar", "Charger", "تفصیل لوڈ کریں", "বিবরণ লোড"],
    wmCertCreateArrival: ["新建认证到货通知", "Create Certified Arrival", "Criar Aviso Certificado", "Créer un avis certifié", "تصدیقی اطلاعنامہ بنائیں", "প্রত্যয়িত আগমন নোট তৈরি"],
    wmCertCreateReceive: ["新建认证收货草稿", "Create Certified Receive", "Criar Recebimento Certificado", "Créer une réception certifiée", "تصدیقی رسید بنائیں", "প্রত্যয়িত প্রাপ্তি তৈরি"],
    wmCertSubmit: ["提交审批", "Submit for Approval", "Enviar para aprovação", "Soumettre", "منظوری کے لیے بھیجیں", "অনুমোদনের জন্য পাঠান"],
    wmCertSync: ["同步流程", "Synchronize", "Sincronizar", "Synchroniser", "ہم آہنگ کریں", "সিঙ্ক করুন"],
    wmCertShelf: ["确认上架", "Confirm Shelf", "Confirmar prateleira", "Confirmer mise en rayon", "上架 کی تصدیق", "শেলফ নিশ্চিত"],
    wmCertExecute: ["执行过账", "Execute Posting", "Executar lançamento", "Exécuter la comptabilisation", "پوسٹنگ عمل میں لائیں", "পোস্টিং সম্পাদন"],
    wmCertRecovery: ["恢复回执", "Recovery", "Recuperação", "Récupération", "بحالی", "পুনরুদ্ধার"],
    wmCertRequestKey: ["请求键", "Request Key", "Chave da solicitação", "Clé de requête", "درخواست کلید", "অনুরোধ কী"],
    wmCertOrderId: ["采购订单 ID", "Purchase Order ID", "ID do pedido", "ID commande", "خرید آرڈر آئی ڈی", "ক্রয় অর্ডার আইডি"],
    wmCertLineId: ["采购行 ID", "Purchase Line ID", "ID da linha", "ID ligne", "آرڈر لائن آئی ڈی", "অর্ডার লাইন আইডি"],
    wmCertVersion: ["预期订单版本", "Expected Order Version", "Versão esperada", "Version attendue", "متوقع ورژن", "প্রত্যাশিত সংস্করণ"],
    wmCertQty: ["数量", "Quantity", "Quantidade", "Quantité", "مقدار", "পরিমাণ"],
    wmCertNoticeName: ["通知名称", "Notice Name", "Nome do aviso", "Nom de l'avis", "اطلاعنامے کا نام", "নোটের নাম"],
    wmCertArrivalDate: ["到货日期", "Arrival Date", "Data de chegada", "Date d'arrivée", "آمدن کی تاریخ", "আগমনের তারিখ"],
    wmCertNoticeId: ["认证到货通知 ID（可选）", "Certified Notice ID (optional)", "ID aviso (opcional)", "ID avis (facultatif)", "تصدیقی اطلاعنامہ (اختیاری)", "প্রত্যয়িত নোট (ঐচ্ছিক)"],
    wmCertNoticeLineId: ["认证到货行 ID（可选）", "Certified Notice Line ID (optional)", "ID linha aviso (opcional)", "ID ligne avis (facultatif)", "اطلاعنامہ لائن (اختیاری)", "নোট লাইন (ঐচ্ছিক)"],
    wmCertWarehouseId: ["仓库 ID", "Warehouse ID", "ID armazém", "ID entrepôt", "گودام آئی ڈی", "গুদাম আইডি"],
    wmCertAreaId: ["库区 ID", "Area ID", "ID área", "ID zone", "ایریا آئی ڈی", "এলাকা আইডি"],
    wmCertLocationId: ["库位 ID", "Location ID", "ID local", "ID emplacement", "مقام آئی ڈی", "অবস্থান আইডি"],
    wmCertActualArrival: ["实际到货日期", "Actual Arrival Date", "Data real de chegada", "Date réelle d'arrivée", "اصل آمدن کی تاریخ", "প্রকৃত আগমন তারিখ"],
    wmCertFlowId: ["流程 ID", "Flow ID", "ID do fluxo", "ID du flux", "فلو آئی ڈی", "প্রবাহ আইডি"],
    wmCertSaved: ["已提交", "Submitted", "Enviado", "Soumis", "جمع ہو گیا", "জমা হয়েছে"],
    wmCertSynced: ["已同步", "Synchronized", "Sincronizado", "Synchronisé", "ہم آہنگ ہو گیا", "সিঙ্ক হয়েছে"],
    wmCertNoData: ["暂无数据", "No data", "Sem dados", "Aucune donnée", "کوئی ڈیٹا نہیں", "কোনো তথ্য নেই"],
    wmCertNoPermission: ["无操作权限", "No permission", "Sem permissão", "Aucune permission", "اجازت نہیں", "অনুমতি নেই"],
    wmCertAllowed: ["可执行操作", "Allowed Actions", "Ações permitidas", "Actions autorisées", "قابل عملیات", "অনুমোদিত কাজ"],
    wmCertProtection: ["来源保护", "Source Protection", "Proteção da origem", "Protection de la source", "ماخذ تحفظ", "উৎস সুরক্ষা"]
  };
  (function () {
    var codes = ["zh", "en", "pt", "fr", "ur", "bn"];
    var dict = { zh: {}, en: {}, pt: {}, fr: {}, ur: {}, bn: {} };
    Object.keys(WM9_TEXTS).forEach(function (key) {
      codes.forEach(function (code, idx) { dict[code][key] = WM9_TEXTS[key][idx]; });
    });
    if (i18n.extend) i18n.extend(dict);
  })();

  function num(value) {
    var v = String(value === null || value === undefined ? "" : value).trim();
    return /^\d+$/.test(v) ? v : "";
  }

  function field(label, control, opts) {
    opts = opts || {};
    return '<label class="field-row' + (opts.full ? " field-row--full" : "") + '">' +
      '<span class="field-label">' + esc(label) + (opts.required ? ' <span class="req">*</span>' : "") + "</span>" +
      control + "</label>";
  }

  function pairsHtml(pairs) {
    return '<div class="detail-grid">' + pairs.map(function (p) {
      return '<div class="detail-item"><span class="detail-label">' + esc(p[0]) +
        '</span><span class="detail-value mono">' + esc(p[1] === null || p[1] === undefined || p[1] === "" ? "—" : p[1]) + "</span></div>";
    }).join("") + "</div>";
  }

  function unwrap(r) {
    var d = (r && r.data) || {};
    return d.data !== undefined ? d.data : d;
  }

  function wmOpenCertifiedWorkbench(initialDomain) {
    var domain = initialDomain === "receive" ? "receive" : "arrivalnotice";
    var state = { context: {}, orders: [], detail: {}, detailId: "" };
    var bodyHtml =
      '<div class="toolbar" style="margin-bottom:10px">' +
        '<select class="select" id="wm-cert-domain">' +
          '<option value="arrivalnotice"' + (domain === "arrivalnotice" ? " selected" : "") + '>' + esc(t("wmCertArrivalDomain")) + "</option>" +
          '<option value="receive"' + (domain === "receive" ? " selected" : "") + '>' + esc(t("wmCertReceiveDomain")) + "</option>" +
        "</select>" +
        '<span class="toolbar-group" style="margin-inline-start:auto" id="wm-cert-actions"></span>' +
      "</div>" +
      '<section class="panel" style="margin-bottom:10px"><h4>' + esc(t("wmCertContext")) + '</h4><div id="wm-cert-context"></div></section>' +
      '<section class="panel" style="margin-bottom:10px"><h4>' + esc(t("wmCertOrders")) + "</h4>" +
        '<div class="toolbar"><input class="input input--search" id="wm-cert-kw" placeholder="' + esc(t("wmCertKeyword")) + '">' +
        '<button type="button" class="btn" id="wm-cert-search">' + esc(t("wmCertSearch")) + "</button></div>" +
        '<div class="table-wrap" id="wm-cert-orders"></div></section>' +
      '<section class="panel"><h4>' + esc(t("wmCertDetail")) + "</h4>" +
        '<div class="toolbar"><input class="input input--num" id="wm-cert-doc-id" placeholder="' + esc(t("wmCertDocId")) + '">' +
        '<button type="button" class="btn" id="wm-cert-load">' + esc(t("wmCertLoad")) + "</button></div>" +
        '<div id="wm-cert-detail"></div></section>' +
      '<p class="modal-error" id="wm-cert-error"></p>';
    var h = root.openModal({
      title: t("wmCertWorkbenchTitle"), size: "xl", body: bodyHtml,
      footer: [{ label: t("close"), onClick: function (handle) { handle.close(); } }],
    });
    var errEl = h.body.querySelector("#wm-cert-error");
    var actionsEl = h.body.querySelector("#wm-cert-actions");
    var contextEl = h.body.querySelector("#wm-cert-context");
    var ordersEl = h.body.querySelector("#wm-cert-orders");
    var detailEl = h.body.querySelector("#wm-cert-detail");
    var kwEl = h.body.querySelector("#wm-cert-kw");
    var docEl = h.body.querySelector("#wm-cert-doc-id");

    function fail(error) { errEl.textContent = (error && error.message) || String(error || ""); }

    function path(suffix) { return "/erp/wm/" + domain + "/certified" + suffix; }

    async function loadContext() {
      var d = unwrap(await api("GET", path("/workflow-context")));
      state.context = d || {};
      var allowed = [];
      if (d.create_allowed) allowed.push(t("wmCertCreateArrival"));
      if (d.submit_allowed) allowed.push(t("wmCertSubmit"));
      if (d.shelf_allowed) allowed.push(t("wmCertShelf"));
      if (d.execute_allowed) allowed.push(t("wmCertExecute"));
      contextEl.innerHTML = pairsHtml([
        [t("wmCertAllowed"), allowed.join(" / ") || "—"],
        [t("wmCertProtection"), "CERTIFIED"],
        ["tenant", d.tenant_id], ["database date", d.database_date],
      ]) + '<div class="toolbar" style="margin-top:8px">' +
        (can("wm:arrivalnotice:add") && domain === "arrivalnotice"
          ? '<button type="button" class="btn btn--primary" id="wm-cert-create-arrival">' + esc(t("wmCertCreateArrival")) + "</button>" : "") +
        (can("wm:receive:add") && domain === "receive"
          ? '<button type="button" class="btn btn--primary" id="wm-cert-create-receive">' + esc(t("wmCertCreateReceive")) + "</button>" : "") +
        "</div>";
      var createArrival = h.body.querySelector("#wm-cert-create-arrival");
      if (createArrival) createArrival.addEventListener("click", openCreateArrival);
      var createReceive = h.body.querySelector("#wm-cert-create-receive");
      if (createReceive) createReceive.addEventListener("click", openCreateReceive);
    }

    async function loadOrders() {
      var rows = unwrap(await api("GET", path("/purchase-orders") + "?keyword=" + encodeURIComponent(kwEl.value.trim()))) || [];
      state.orders = rows;
      ordersEl.innerHTML = rows.length
        ? '<table><thead><tr><th>' + esc(t("wmCertOrderId")) + "</th><th>NO</th><th>" + esc(t("wmCertNoticeName")) +
          '</th><th>' + esc(t("wmCertVersion")) + '</th><th>' + esc(t("wmCertDetail")) + "</th></tr></thead><tbody>" +
          rows.map(function (o) {
            return "<tr><td class=\"mono\">" + esc(String(o.order_id)) + "</td><td class=\"mono\">" + esc(o.order_no || "") +
              "</td><td>" + esc(o.vendor_name || "") + "</td><td>" + esc(String(o.certified_version || 1)) +
              '</td><td><button type="button" class="btn-link" data-cert-order="' + esc(String(o.order_id)) + '">' + esc(t("wmCertDetail")) + "</button></td></tr>";
          }).join("") + "</tbody></table>"
        : '<div class="empty" style="padding:12px">' + esc(t("wmCertNoData")) + "</div>";
      Array.prototype.forEach.call(ordersEl.querySelectorAll("[data-cert-order]"), function (btn) {
        btn.addEventListener("click", function () { openOrderDetail(btn.getAttribute("data-cert-order")); });
      });
    }

    async function openOrderDetail(id) {
      var d = unwrap(await api("GET", path("/order/" + encodeURIComponent(num(id)) + "/workflow-detail"))) || {};
      root.openModal({
        title: t("wmCertDetail") + " · " + id, size: "lg",
        body: pairsHtml([
          [t("wmCertProtection"), d.protection],
          [t("wmCertAllowed"), String(d.source_complete)],
          ["order", JSON.stringify(d.order || {})],
          ["lines", JSON.stringify(d.order_lines || [])],
        ]),
        footer: [{ label: t("close"), onClick: function (dh) { dh.close(); } }],
      });
    }

    async function loadDetail() {
      var id = num(docEl.value);
      if (!id) { errEl.textContent = t("wmCertDocId"); return; }
      state.detail = unwrap(await api("GET", path("/" + encodeURIComponent(id) + "/workflow-detail"))) || {};
      state.detailId = id;
      var d = state.detail;
      var actions = "";
      if (domain === "arrivalnotice") {
        if (can("wm:arrivalnotice:submit")) {
          actions += '<button type="button" class="btn" id="wm-cert-submit">' + esc(t("wmCertSubmit")) + "</button>";
          actions += '<button type="button" class="btn" id="wm-cert-sync">' + esc(t("wmCertSync")) + "</button>";
        }
      } else {
        if (can("wm:receive:submit")) actions += '<button type="button" class="btn" id="wm-cert-submit">' + esc(t("wmCertSubmit")) + "</button>";
        if (can("wm:receive:shelf")) actions += '<button type="button" class="btn" id="wm-cert-shelf">' + esc(t("wmCertShelf")) + "</button>";
        if (can("wm:receive:execute")) actions += '<button type="button" class="btn" id="wm-cert-execute">' + esc(t("wmCertExecute")) + "</button>";
        if (can("wm:receive:query")) actions += '<button type="button" class="btn" id="wm-cert-recovery">' + esc(t("wmCertRecovery")) + "</button>";
      }
      detailEl.innerHTML = pairsHtml([
        [t("wmCertDocId"), id], [t("wmCertProtection"), d.protection],
        [t("wmCertAllowed"), String(d.source_complete)],
        ["workflow", JSON.stringify(d.workflow || {})],
        ["posting", JSON.stringify(d.posting || {})],
      ]) + '<div class="toolbar" style="margin-top:8px">' + actions + "</div>";
      var submit = h.body.querySelector("#wm-cert-submit");
      if (submit) submit.addEventListener("click", async function () {
        var flowId = num(window.prompt(t("wmCertFlowId"), "1"));
        if (!flowId) return;
        await api("POST", path("/" + encodeURIComponent(id) + "/submit") + "?selectFlowId=" + flowId, {});
        root.toast(t("wmCertSaved"), "success");
        await loadDetail();
      });
      var sync = h.body.querySelector("#wm-cert-sync");
      if (sync) sync.addEventListener("click", async function () {
        var r = unwrap(await api("POST", path("/" + encodeURIComponent(id) + "/synchronize"), {}));
        root.toast(t("wmCertSynced") + ": " + (r && r.status ? r.status : ""), "success");
        await loadDetail();
      });
      var shelf = h.body.querySelector("#wm-cert-shelf");
      if (shelf) shelf.addEventListener("click", async function () {
        await api("POST", path("/shelf/" + encodeURIComponent(id)), {});
        root.toast(t("wmCertSaved"), "success");
        await loadDetail();
      });
      var execute = h.body.querySelector("#wm-cert-execute");
      if (execute) execute.addEventListener("click", async function () {
        await api("POST", path("/execute/" + encodeURIComponent(id)), {});
        root.toast(t("wmCertSaved"), "success");
        await loadDetail();
      });
      var recovery = h.body.querySelector("#wm-cert-recovery");
      if (recovery) recovery.addEventListener("click", async function () {
        var rec = unwrap(await api("GET", path("/recovery/" + encodeURIComponent(id))));
        root.openModal({
          title: t("wmCertRecovery"), size: "lg",
          body: pairsHtml([
            [t("wmCertDocId"), id], ["state", rec.consumption_state],
            ["posted", rec.posted_at], ["fingerprint", rec.source_fingerprint],
            ["events", JSON.stringify(rec.consumption_events || [])],
          ]),
          footer: [{ label: t("close"), onClick: function (dh) { dh.close(); } }],
        });
      });
    }

    function openCreateArrival() {
      var today = new Date().toISOString().slice(0, 10);
      root.openModal({
        title: t("wmCertCreateArrival"), size: "lg",
        body: '<div class="form-grid">' +
          field(t("wmCertRequestKey"), '<input class="input mono" id="wca-key" maxlength="128">', { required: true }) +
          field(t("wmCertOrderId"), '<input class="input input--num" id="wca-order" inputmode="numeric">', { required: true }) +
          field(t("wmCertLineId"), '<input class="input input--num" id="wca-line" inputmode="numeric">', { required: true }) +
          field(t("wmCertVersion"), '<input class="input input--num" id="wca-ver" value="1">', { required: true }) +
          field(t("wmCertQty"), '<input class="input input--num" id="wca-qty" inputmode="decimal" value="1">', { required: true }) +
          field(t("wmCertNoticeName"), '<input class="input" id="wca-name">', { required: true }) +
          field(t("wmCertArrivalDate"), '<input class="input" type="date" id="wca-date" value="' + today + '">', { required: true }) +
          '</div><p class="modal-error" id="wca-error"></p>',
        footer: [
          { label: t("cancel"), onClick: function (dh) { dh.close(); } },
          { label: t("save"), kind: "primary", onClick: async function (dh, btn) {
            var err = dh.body.querySelector("#wca-error");
            err.textContent = "";
            var payload = {
              requestKey: dh.body.querySelector("#wca-key").value.trim(),
              orderId: num(dh.body.querySelector("#wca-order").value),
              purchaseLineId: num(dh.body.querySelector("#wca-line").value),
              expectedOrderVersion: num(dh.body.querySelector("#wca-ver").value),
              quantity: dh.body.querySelector("#wca-qty").value.trim(),
              noticeName: dh.body.querySelector("#wca-name").value.trim(),
              arrivalDate: dh.body.querySelector("#wca-date").value,
            };
            if (!payload.requestKey || !payload.orderId || !payload.purchaseLineId || !payload.quantity || !payload.noticeName || !payload.arrivalDate) {
              err.textContent = t("billRequired"); return;
            }
            btn.disabled = true;
            try {
              var r = unwrap(await api("POST", "/erp/wm/arrivalnotice/certified", payload));
              root.toast(t("wmCertSaved") + ": " + r.notice_code, "success");
              dh.close(); docEl.value = String(r.notice_id); await loadDetail(); await loadOrders();
            } catch (e) { err.textContent = e.message; } finally { btn.disabled = false; }
          } },
        ],
      });
    }

    function openCreateReceive() {
      var today = new Date().toISOString().slice(0, 10);
      root.openModal({
        title: t("wmCertCreateReceive"), size: "lg",
        body: '<div class="form-grid">' +
          field(t("wmCertRequestKey"), '<input class="input mono" id="wcr-key" maxlength="128">', { required: true }) +
          field(t("wmCertOrderId"), '<input class="input input--num" id="wcr-order" inputmode="numeric">', { required: true }) +
          field(t("wmCertLineId"), '<input class="input input--num" id="wcr-line" inputmode="numeric">', { required: true }) +
          field(t("wmCertVersion"), '<input class="input input--num" id="wcr-ver" value="1">', { required: true }) +
          field(t("wmCertQty"), '<input class="input input--num" id="wcr-qty" inputmode="decimal" value="1">', { required: true }) +
          field(t("wmCertWarehouseId"), '<input class="input input--num" id="wcr-wh" inputmode="numeric">', { required: true }) +
          field(t("wmCertAreaId"), '<input class="input input--num" id="wcr-area" inputmode="numeric">', { required: true }) +
          field(t("wmCertLocationId"), '<input class="input input--num" id="wcr-loc" inputmode="numeric">', { required: true }) +
          field(t("wmCertActualArrival"), '<input class="input" type="date" id="wcr-date" value="' + today + '">', { required: true }) +
          field(t("wmCertNoticeId"), '<input class="input input--num" id="wcr-nid" inputmode="numeric">') +
          field(t("wmCertNoticeLineId"), '<input class="input input--num" id="wcr-nlid" inputmode="numeric">') +
          '</div><p class="modal-error" id="wcr-error"></p>',
        footer: [
          { label: t("cancel"), onClick: function (dh) { dh.close(); } },
          { label: t("save"), kind: "primary", onClick: async function (dh, btn) {
            var err = dh.body.querySelector("#wcr-error");
            err.textContent = "";
            var payload = {
              requestKey: dh.body.querySelector("#wcr-key").value.trim(),
              orderId: num(dh.body.querySelector("#wcr-order").value),
              purchaseLineId: num(dh.body.querySelector("#wcr-line").value),
              expectedOrderVersion: num(dh.body.querySelector("#wcr-ver").value),
              quantity: dh.body.querySelector("#wcr-qty").value.trim(),
              warehouseId: num(dh.body.querySelector("#wcr-wh").value),
              areaId: num(dh.body.querySelector("#wcr-area").value),
              locationId: num(dh.body.querySelector("#wcr-loc").value),
              actualArrivalDate: dh.body.querySelector("#wcr-date").value,
            };
            var nid = num(dh.body.querySelector("#wcr-nid").value);
            var nlid = num(dh.body.querySelector("#wcr-nlid").value);
            if (nid && nlid) { payload.noticeId = nid; payload.noticeLineId = nlid; }
            if (!payload.requestKey || !payload.orderId || !payload.purchaseLineId || !payload.quantity ||
                !payload.warehouseId || !payload.areaId || !payload.locationId || !payload.actualArrivalDate) {
              err.textContent = t("billRequired"); return;
            }
            btn.disabled = true;
            try {
              var r = unwrap(await api("POST", "/erp/wm/receive/certified/draft", payload));
              root.toast(t("wmCertSaved") + ": " + r.receive_code, "success");
              dh.close(); domain = "receive"; docEl.value = String(r.receive_id); await loadDetail();
            } catch (e) { err.textContent = e.message; } finally { btn.disabled = false; }
          } },
        ],
      });
    }

    h.body.querySelector("#wm-cert-domain").addEventListener("change", async function (e) {
      domain = e.target.value === "receive" ? "receive" : "arrivalnotice";
      docEl.value = "";
      try { await loadContext(); await loadOrders(); detailEl.innerHTML = ""; } catch (error) { fail(error); }
    });
    h.body.querySelector("#wm-cert-search").addEventListener("click", function () { loadOrders().catch(fail); });
    h.body.querySelector("#wm-cert-load").addEventListener("click", function () { loadDetail().catch(fail); });
    loadContext().catch(fail);
    loadOrders().catch(fail);
    return h;
  }

  root.wmOpenCertifiedWorkbench = wmOpenCertifiedWorkbench;
})();
