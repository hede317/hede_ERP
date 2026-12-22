(function () {
  "use strict";

  // Day 22 / Batch B-7：序列号档案页的手工发号、未使用手工SN退休与外部别名登记弹窗。
  // 对应后端 SerialIdentityController：POST /sn/reserve、POST /sn/{id}/retire、POST /sn/{id}/aliases。
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var can = function (perm) { return root.can ? root.can(perm) : true; };

  var WM7_TEXTS = {
    wmSnReserve: ["手工发号", "Manual SN Issue", "Emissão manual de SN", "Émission manuelle de SN", "دستی SN جاری کریں", "ম্যানুয়াল SN ইস্যু"],
    wmSnReserveTitle: ["手工登记序列号", "Manual SN Registration", "Registro manual de SN", "Enregistrement manuel de SN", "دستی SN رجسٹریشن", "ম্যানুয়াল SN নিবন্ধন"],
    wmSnReservedOk: ["已发号 {n} 个SN：{codes}", "Issued {n} SN: {codes}", "Emitidos {n} SN: {codes}", "Émis {n} SN : {codes}", "{n} SN جاری: {codes}", "{n}টি SN ইস্যু: {codes}"],
    wmSnMaterialId: ["物料ID", "Material ID", "ID do material", "ID matériau", "مواد آئی ڈی", "উপাদান আইডি"],
    wmSnQuantity: ["数量", "Quantity", "Quantidade", "Quantité", "مقدار", "পরিমাণ"],
    wmSnRuleId: ["规则ID（可选）", "Rule ID (optional)", "ID da regra (opcional)", "ID règle (facultatif)", "اصول آئی ڈی (اختیاری)", "নিয়ম আইডি (ঐচ্ছিক)"],
    wmSnBatchId: ["批次ID（可选）", "Batch ID (optional)", "ID do lote (opcional)", "ID lot (facultatif)", "بیچ آئی ڈی (اختیاری)", "ব্যাচ আইডি (ঐচ্ছিক)"],
    wmSnRetire: ["退休", "Retire", "Aposentar", "Retirer", "ریٹائر", "অবসর"],
    wmSnRetireTitle: ["未使用手工SN退休", "Retire Unused Manual SN", "Aposentar SN manual não usado", "Retirer un SN manuel inutilisé", "غیر استعمال شدہ دستی SN ریٹائر کریں", "অব্যবহৃত ম্যানুয়াল SN অবসর"],
    wmSnRetireVersion: ["身份版本", "Identity Version", "Versão da identidade", "Version d'identité", "شناخت ورژن", "পরিচয় সংস্করণ"],
    wmSnReason: ["退休原因", "Retirement Reason", "Motivo da aposentadoria", "Motif du retrait", "ریٹائرمنٹ وجہ", "অবসরের কারণ"],
    wmSnAlias: ["别名", "Alias", "Alias", "Alias", "عرف", "উপনাম"],
    wmSnAliasTitle: ["登记外部别名", "Register External Alias", "Registrar alias externo", "Enregistrer un alias externe", "بیرونی عرف درج کریں", "বাহ্যিক উপনাম নিবন্ধন"],
    wmSnAliasSource: ["别名来源", "Alias Source", "Origem do alias", "Source de l'alias", "عرف ماخذ", "উপনাম উৎস"],
    wmSnAliasSourceId: ["来源主体ID", "Source Subject ID", "ID do sujeito de origem", "ID du sujet source", "ماخذ آئی ڈی", "উৎস আইডি"],
    wmSnAliasCode: ["外部编码", "External Code", "Código externo", "Code externe", "بیرونی کوڈ", "বাহ্যিক কোড"],
    wmNoPermission: ["无操作权限", "No permission", "Sem permissão", "Aucune permission", "اجازت نہیں", "অনুমতি নেই"]
  };
  (function () {
    var codes = ["zh", "en", "pt", "fr", "ur", "bn"];
    var dict = { zh: {}, en: {}, pt: {}, fr: {}, ur: {}, bn: {} };
    Object.keys(WM7_TEXTS).forEach(function (key) {
      codes.forEach(function (code, idx) { dict[code][key] = WM7_TEXTS[key][idx]; });
    });
    if (i18n.extend) i18n.extend(dict);
  })();

  function cmd(prefix) {
    return (prefix + Date.now().toString(36) + Math.random().toString(36).slice(2, 6)).slice(0, 36);
  }

  function field(label, control, opts) {
    opts = opts || {};
    return (
      '<label class="field-row' + (opts.full ? " field-row--full" : "") + '">' +
      '<span class="field-label">' + esc(label) + (opts.required ? ' <span class="req">*</span>' : "") + "</span>" +
      control +
      "</label>"
    );
  }

  function wmOpenSnReserve(onDone) {
    if (!can("wm:sn:add")) { root.toast(t("wmNoPermission"), "error"); return; }
    root.openModal({
      title: t("wmSnReserveTitle"),
      size: "lg",
      body:
        '<div class="form-grid">' +
        field(t("wmSnMaterialId"), '<input class="input" id="snr-material" inputmode="numeric">', { required: true }) +
        field(t("wmSnQuantity"), '<input class="input input--num" id="snr-qty" inputmode="numeric" value="1">', { required: true }) +
        field(t("wmSnRuleId"), '<input class="input" id="snr-rule" inputmode="numeric">') +
        field(t("wmSnBatchId"), '<input class="input" id="snr-batch" inputmode="numeric">') +
        '</div><p class="modal-error" id="snr-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "snr-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#snr-error");
            errEl.textContent = "";
            var materialId = Number(h.body.querySelector("#snr-material").value.trim());
            var quantity = Number(h.body.querySelector("#snr-qty").value.trim());
            var ruleText = h.body.querySelector("#snr-rule").value.trim();
            var batchText = h.body.querySelector("#snr-batch").value.trim();
            if (!materialId || !quantity) { errEl.textContent = t("billRequired"); return; }
            var payload = { commandId: cmd("SNR"), materialId: materialId, quantity: quantity, sourceType: "ERP_MANUAL" };
            if (ruleText) payload.ruleId = Number(ruleText);
            if (batchText) payload.batchId = Number(batchText);
            btn.disabled = true;
            try {
              var res = await api("POST", "/api/v1/erp/wm/sn/reserve", payload);
              var codes = (((res && res.data) || {}).identities || []).map(function (x) { return x.sn_code; });
              root.toast(t("wmSnReservedOk", { n: codes.length, codes: codes.join(", ") }), "success");
              h.close();
              if (onDone) await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  function wmOpenSnRetire(row, onDone) {
    if (!can("wm:sn:remove")) { root.toast(t("wmNoPermission"), "error"); return; }
    row = row || {};
    root.openModal({
      title: t("wmSnRetireTitle"),
      size: "sm",
      body:
        '<p class="panel-note mono">' + esc(row.sn_code || "") + "</p>" +
        '<div class="form-grid">' +
        field(t("wmSnRetireVersion"), '<input class="input" id="snrt-version" value="' + esc(String(row.identity_version || 1)) + '" readonly>') +
        field(t("wmSnReason"), '<input class="input" id="snrt-reason" maxlength="500">', { full: true, required: true }) +
        '</div><p class="modal-error" id="snrt-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("wmSnRetire"),
          kind: "primary",
          id: "snrt-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#snrt-error");
            errEl.textContent = "";
            var expectedVersion = Number(h.body.querySelector("#snrt-version").value.trim());
            var reason = h.body.querySelector("#snrt-reason").value.trim();
            if (!reason) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/sn/" + encodeURIComponent(row.sn_id) + "/retire", {
                commandId: cmd("SNRT"), expectedVersion: expectedVersion, reason: reason,
              });
              root.toast(t("savedOk"), "success");
              h.close();
              if (onDone) await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  function wmOpenSnAlias(row, onDone) {
    if (!can("wm:sn:edit")) { root.toast(t("wmNoPermission"), "error"); return; }
    row = row || {};
    root.openModal({
      title: t("wmSnAliasTitle"),
      size: "sm",
      body:
        '<p class="panel-note mono">' + esc(row.sn_code || "") + "</p>" +
        '<div class="form-grid">' +
        field(t("wmSnAliasSource"), '<select class="select" id="sna-source"><option value="SUPPLIER">SUPPLIER</option><option value="CUSTOMER">CUSTOMER</option><option value="LEGACY_ERP">LEGACY_ERP</option><option value="LEGACY_MES">LEGACY_MES</option></select>', { required: true }) +
        field(t("wmSnAliasSourceId"), '<input class="input" id="sna-source-id" inputmode="numeric">') +
        field(t("wmSnAliasCode"), '<input class="input" id="sna-code" maxlength="128">', { full: true, required: true }) +
        '</div><p class="modal-error" id="sna-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "sna-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#sna-error");
            errEl.textContent = "";
            var sourceType = h.body.querySelector("#sna-source").value;
            var sourceText = h.body.querySelector("#sna-source-id").value.trim();
            var code = h.body.querySelector("#sna-code").value.trim();
            if (!code) { errEl.textContent = t("billRequired"); return; }
            var payload = { commandId: cmd("SNA"), sourceType: sourceType, code: code };
            if (sourceText) payload.sourceId = Number(sourceText);
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/sn/" + encodeURIComponent(row.sn_id) + "/aliases", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              if (onDone) await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  root.wmOpenSnReserve = wmOpenSnReserve;
  root.wmOpenSnRetire = wmOpenSnRetire;
  root.wmOpenSnAlias = wmOpenSnAlias;
})();
