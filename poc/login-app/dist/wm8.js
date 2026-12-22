(function () {
  "use strict";

  // Day 23 / Batch B-8：委外发料 / 委外收货弹窗（挂在委外加工单列表行操作）。
  // 对应后端 WmSubcontractIssueController / WmSubcontractReceiveController 19 个接口。
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;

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
    wmScQtyRequired: ["请输入大于 0 的收货数量", "Enter a receive quantity greater than 0", "Informe uma quantidade maior que 0", "Saisissez une quantité supérieure à 0", "صفر سے زیادہ مقدار درج کریں", "শূন্যের বেশি পরিমাণ দিন"]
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

  function wmOpenSubcontractFlow(row, reload) {
    row = row || {};
    var scId = row.subcontract_id;
    var targetWh = row.target_warehouse_id;
    var bodyHtml =
      '<p class="panel-note mono">' + esc(row.subcontract_no || "") + " · " + esc(row.material_name || "") + " · " +
        esc(t("colPlannedQty")) + " " + esc(fmtQty(row.planned_qty)) + "</p>" +
      '<section class="panel" style="margin-top:10px">' +
        '<div class="toolbar"><strong>' + esc(t("wmScIssueSection")) + "</strong>" +
          '<span class="toolbar-group" style="margin-left:auto">' +
            '<button type="button" class="btn btn--primary" id="wm-sc-issue-create">' + esc(t("wmScCreateIssue")) + "</button>" +
          "</span></div>" +
        '<div class="table-wrap" id="wm-sc-issues"></div>' +
      "</section>" +
      '<section class="panel">' +
        '<div class="toolbar"><strong>' + esc(t("wmScReceiveSection")) + "</strong>" +
          '<span class="toolbar-group" style="margin-left:auto">' +
            '<input class="input input--num" id="wm-sc-rec-qty" style="width:110px" inputmode="decimal" placeholder="' + esc(t("wmScReceiveQty")) + '" value="1">' +
            '<select class="select" id="wm-sc-rec-loc" style="max-width:220px"></select>' +
            '<button type="button" class="btn btn--primary" id="wm-sc-receive-create">' + esc(t("wmScCreateReceive")) + "</button>" +
          "</span></div>" +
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
    var receiveCreateBtn = h.body.querySelector("#wm-sc-receive-create");

    function fail(error) {
      errorEl.textContent = (error && error.message) || String(error || "");
    }

    async function loadLocations() {
      locSelect.innerHTML = '<option value="">' + esc(t("wmScReceiveLocation")) + "</option>";
      if (!targetWh) return;
      try {
        var body = await api("GET", "/api/v1/erp/wm/sc-receive/locations/" + encodeURIComponent(targetWh));
        var locs = (body && body.data) || [];
        locSelect.innerHTML = '<option value="">' + esc(t("wmScReceiveLocation")) + "</option>" +
          locs.map(function (l) {
            return '<option value="' + esc(String(l.location_id)) + '">' + esc((l.location_code || "") + " " + (l.location_name || "")) + "</option>";
          }).join("");
      } catch (error) {
        // 无库位权限或无可用库位时保持空选项
      }
    }

    function renderIssues(rows) {
      if (!rows.length) {
        issuesEl.innerHTML = '<div class="empty" style="padding:14px">' + esc(t("wmScNoIssues")) + "</div>";
        return;
      }
      var html = '<table><thead><tr><th>' + esc(t("wmScColNo")) + "</th><th>" + esc(t("wmScColStatus")) + "</th><th class=\"num\">" +
        esc(t("wmScColQty")) + "</th><th>" + esc(t("wmScColDate")) + "</th><th>" + esc(t("wmScColActions")) + "</th></tr></thead><tbody>";
      rows.forEach(function (r) {
        var id = esc(String(r.issue_id));
        var draft = r.status === "DRAFT";
        var actions = "";
        if (draft) {
          actions = '<button type="button" class="btn-link" data-issue-post="' + id + '">' + esc(t("wmScPost")) + "</button>" +
            '<button type="button" class="btn-link btn-link--danger" data-issue-delete="' + id + '">' + esc(t("wmScDelete")) + "</button>";
        }
        html += "<tr><td class=\"mono\">" + esc(r.issue_no || "") + "</td><td><span class=\"tag tag--" + (draft ? "muted" : "ok") + "\">" +
          esc(statusLabel(r.status)) + "</span></td><td class=\"num\">" + esc(fmtQty(r.total_qty)) + "</td><td>" +
          esc(String(r.issue_date || "").slice(0, 10)) + '</td><td class="actions-cell">' + actions + "</td></tr>";
      });
      issuesEl.innerHTML = html + "</tbody></table>";
      Array.prototype.forEach.call(issuesEl.querySelectorAll("[data-issue-post]"), function (btn) {
        btn.addEventListener("click", async function () {
          errorEl.textContent = "";
          try {
            await api("PUT", "/api/v1/erp/wm/sc-issue/post/" + encodeURIComponent(btn.getAttribute("data-issue-post")));
            root.toast(t("wmScPostedOk"), "success");
            await loadIssues();
            if (reload) await reload();
          } catch (error) { fail(error); }
        });
      });
      Array.prototype.forEach.call(issuesEl.querySelectorAll("[data-issue-delete]"), function (btn) {
        btn.addEventListener("click", async function () {
          errorEl.textContent = "";
          try {
            await api("DELETE", "/api/v1/erp/wm/sc-issue/" + encodeURIComponent(btn.getAttribute("data-issue-delete")));
            root.toast(t("wmScDeletedOk"), "success");
            await loadIssues();
            if (reload) await reload();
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
        var id = esc(String(r.receive_id));
        var draft = r.status === "DRAFT";
        var actions = "";
        if (draft) {
          actions += '<button type="button" class="btn-link" data-recv-post="' + id + '">' + esc(t("wmScPost")) + "</button>";
          if (r.iqc_status && r.iqc_status !== "EXEMPT" && r.iqc_status !== "QUALIFIED") {
            actions += '<button type="button" class="btn-link" data-recv-iqc="' + id + '">' + esc(t("wmScEnsureIqc")) + "</button>";
          }
          actions += '<button type="button" class="btn-link btn-link--danger" data-recv-delete="' + id + '">' + esc(t("wmScDelete")) + "</button>";
        }
        html += "<tr><td class=\"mono\">" + esc(r.receive_no || "") + "</td><td><span class=\"tag tag--" + (draft ? "muted" : "ok") + "\">" +
          esc(statusLabel(r.status)) + "</span></td><td class=\"num\">" + esc(fmtQty(r.received_qty)) + "</td><td>" +
          esc(r.iqc_status || "") + '</td><td class="actions-cell">' + actions + "</td></tr>";
      });
      receivesEl.innerHTML = html + "</tbody></table>";
      Array.prototype.forEach.call(receivesEl.querySelectorAll("[data-recv-post]"), function (btn) {
        btn.addEventListener("click", async function () {
          errorEl.textContent = "";
          try {
            await api("PUT", "/api/v1/erp/wm/sc-receive/post/" + encodeURIComponent(btn.getAttribute("data-recv-post")), {});
            root.toast(t("wmScPostedOk"), "success");
            await loadReceives();
            if (reload) await reload();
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
          try {
            await api("DELETE", "/api/v1/erp/wm/sc-receive/" + encodeURIComponent(btn.getAttribute("data-recv-delete")));
            root.toast(t("wmScDeletedOk"), "success");
            await loadReceives();
            if (reload) await reload();
          } catch (error) { fail(error); }
        });
      });
    }

    async function loadIssues() {
      var body = await api("GET", "/api/v1/erp/wm/sc-issue/list/" + encodeURIComponent(scId));
      renderIssues((body && body.data) || []);
    }

    async function loadReceives() {
      var body = await api("GET", "/api/v1/erp/wm/sc-receive/list/" + encodeURIComponent(scId));
      renderReceives((body && body.data) || []);
    }

    issueCreateBtn.addEventListener("click", async function () {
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
        root.toast(t("wmScIssueCreated"), "success");
        await loadIssues();
        if (reload) await reload();
      } catch (error) { fail(error); }
    });

    receiveCreateBtn.addEventListener("click", async function () {
      errorEl.textContent = "";
      var qty = Number(String(qtyInput.value || "").trim());
      if (!qty || qty <= 0) {
        errorEl.textContent = t("wmScQtyRequired");
        return;
      }
      try {
        var payload = { subcontractId: scId, receivedQty: qty };
        if (locSelect.value) payload.targetLocationId = Number(locSelect.value);
        await api("POST", "/api/v1/erp/wm/sc-receive", payload);
        root.toast(t("wmScReceiveCreated"), "success");
        await loadReceives();
        if (reload) await reload();
      } catch (error) { fail(error); }
    });

    loadLocations();
    loadIssues().catch(fail);
    loadReceives().catch(fail);
    return h;
  }

  root.wmOpenSubcontractFlow = wmOpenSubcontractFlow;
})();
