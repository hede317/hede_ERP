(function () {
  "use strict";

  // Day 21 / Batch B-6：库存可供量解释（WmStockAvailabilityController）与仓库孪生（WmWarehouseTwinController）前端视图。
  // 由库存台账行提供“可用量”入口、仓库设置行提供“孪生”入口，统一复用 workspace.js 的 openModal / toast。
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var can = function (perm) { return root.can ? root.can(perm) : true; };

  var WM6_TEXTS = {
    wmAvailability: ["可用量", "Availability", "Disponibilidade", "Disponibilité", "دستیابی", "উপলব্ধতা"],
    wmAvailabilityTitle: ["库存可供量解释", "Stock availability", "Disponibilidade de estoque", "Disponibilité du stock", "اسٹاک دستیابی", "স্টক উপলব্ধতা"],
    wmOnHandQty: ["在库量", "On hand", "Em estoque", "En stock", "دستی موجود", "হাতে আছে"],
    wmEligibleQty: ["合格可供量", "Eligible qty", "Qtd. elegível", "Qté éligible", "اہل مقدار", "যোগ্য পরিমাণ"],
    wmReservedQtyLabel: ["已预留", "Reserved", "Reservado", "Réservé", "ریزرو", "সংরক্ষিত"],
    wmFrozenQty: ["冻结量", "Frozen", "Congelado", "Gelé", "منجمد", "হিমায়িত"],
    wmExpiredQty: ["过期量", "Expired", "Expirado", "Expiré", "میعاد ختم", "মেয়াদোত্তীর্ণ"],
    wmLots: ["批次明细", "Lots", "Lotes", "Lots", "لاٹس", "লট"],
    wmReasons: ["不可供原因", "Reasons", "Motivos", "Raisons", "وجوہات", "কারণ"],
    wmTwin: ["仓库孪生", "Twin", "Gêmeo", "Jumeau", "جڑواں", "যমজ"],
    wmTwinTitle: ["仓库孪生快照", "Warehouse twin snapshot", "Instantâneo gêmeo do armazém", "Instantané jumeau de l'entrepôt", "گودام جڑواں اسنیپ شاٹ", "গুদাম যমজ স্ন্যাপশট"],
    wmTwinAreas: ["库区与库位", "Areas & locations", "Áreas e locais", "Zones et emplacements", "ایریا و لوکیشن", "এরিয়া ও অবস্থান"],
    wmTwinItems: ["库存明细", "Inventory items", "Itens de estoque", "Articles en stock", "اسٹاک تفصیل", "ইনভেন্টরি আইটেম"],
    wmTwinAsOf: ["快照时间", "Snapshot at", "Instantâneo em", "Instantané à", "اسنیپ شاٹ وقت", "স্ন্যাপশট সময়"],
    wmTwinTruncated: ["结果已截断", "Truncated", "Truncado", "Tronqué", "مختصر", "ছাঁটা"],
    wmTwinOccupied: ["占用库位", "Occupied", "Ocupados", "Occupés", "مصروف", "দখলকৃত"],
    wmTwinEmpty: ["空闲库位", "Empty", "Vazios", "Vides", "خالی", "খালি"],
    wmTwinLocked: ["锁定库位", "Locked", "Bloqueados", "Verrouillés", "مقفل", "লককৃত"],
    wmTwinWarning: ["预警库位", "Warning", "Alerta", "Alerte", "انتباہ", "সতর্কতা"],
    wmTwinTotal: ["库位总数", "Total locations", "Total de locais", "Total emplacements", "کل لوکیشن", "মোট অবস্থান"],
    wmQtyLabel: ["数量", "Qty", "Qtd.", "Qté", "مقدار", "পরিমাণ"],
    wmNoPermission: ["无操作权限", "No permission", "Sem permissão", "Aucune permission", "اجازت نہیں", "অনুমতি নেই"]
  };
  (function () {
    var codes = ["zh", "en", "pt", "fr", "ur", "bn"];
    var dict = { zh: {}, en: {}, pt: {}, fr: {}, ur: {}, bn: {} };
    Object.keys(WM6_TEXTS).forEach(function (key) {
      codes.forEach(function (code, idx) { dict[code][key] = WM6_TEXTS[key][idx]; });
    });
    if (i18n.extend) i18n.extend(dict);
  })();

  function qty(value) {
    var n = Number(value);
    if (!isFinite(n)) return value === null || value === undefined ? "—" : String(value);
    return String(Math.round(n * 10000) / 10000);
  }

  function card(label, value, cls) {
    return '<div class="panel" style="padding:10px 14px;min-width:120px;flex:1"><div class="panel-note">' + esc(label) + '</div><div style="font-size:20px;font-weight:600" class="' + (cls || "") + '">' + esc(value) + "</div></div>";
  }

  async function wmOpenAvailability(materialId, warehouseId, materialName) {
    if (!can("wm:stock:list")) { root.toast(t("wmNoPermission"), "error"); return; }
    var query = "?materialId=" + encodeURIComponent(materialId) + (warehouseId ? "&warehouseId=" + encodeURIComponent(warehouseId) : "");
    try {
      var body = await api("GET", "/api/v1/erp/wm/stock/availability" + query);
      var d = body.data || {};
      var lots = Array.isArray(d.lots) ? d.lots : [];
      var lotRows = lots.map(function (lot) {
        var reasons = Array.isArray(lot.reasons) ? lot.reasons.join(", ") : "";
        return (
          "<tr>" +
          '<td class="mono">' + esc(lot.stock_id || "—") + "</td>" +
          "<td>" + esc(lot.batch_code || "—") + "</td>" +
          '<td class="num">' + esc(qty(lot.stock_qty)) + "</td>" +
          '<td class="num">' + esc(qty(lot.reserved_qty)) + "</td>" +
          '<td class="num">' + esc(qty(lot.eligible_qty)) + "</td>" +
          '<td>' + (reasons ? '<span class="tag tag--warn">' + esc(reasons) + "</span>" : '<span class="tag tag--ok">OK</span>') + "</td>" +
          "</tr>"
        );
      }).join("");
      var html =
        '<div class="panel-note" style="margin-bottom:10px">' + esc(materialName || ("#" + materialId)) + " · " + esc(d.policy_version || "") + "</div>" +
        '<div style="display:flex;gap:10px;flex-wrap:wrap;margin-bottom:12px">' +
        card(t("wmOnHandQty"), qty(d.on_hand_qty)) +
        card(t("wmReservedQtyLabel"), qty(d.reserved_qty)) +
        card(t("wmEligibleQty"), qty(d.eligible_qty), "text-ok") +
        card(t("wmFrozenQty"), qty(d.frozen_qty)) +
        card(t("wmExpiredQty"), qty(d.expired_qty)) +
        "</div>" +
        '<h4 style="margin:10px 0 6px">' + esc(t("wmLots")) + "</h4>" +
        '<div class="table-wrap"><table><thead><tr><th>ID</th><th>' + esc(t("colBatchCode") || "批次") + '</th><th class="num">' + esc(t("wmQtyLabel")) +
        '</th><th class="num">' + esc(t("wmReservedQtyLabel")) + '</th><th class="num">' + esc(t("wmEligibleQty")) + "</th><th>" + esc(t("wmReasons")) + "</th></tr></thead><tbody>" +
        (lotRows || '<tr><td colspan="6" class="empty">' + esc(t("noData")) + "</td></tr>") +
        "</tbody></table></div>";
      root.openModal({
        title: t("wmAvailabilityTitle"),
        size: "lg",
        body: html,
        footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
      });
    } catch (error) {
      root.toast(t("opFailed", { msg: error.message }), "error");
    }
  }

  async function wmOpenTwin(warehouseId, warehouseName) {
    if (!can("wm:warehouse:list")) { root.toast(t("wmNoPermission"), "error"); return; }
    try {
      var body = await api("GET", "/api/v1/erp/wm/warehouse/" + encodeURIComponent(warehouseId) + "/twin");
      var d = body.data || {};
      var wh = d.warehouse || {};
      var areas = Array.isArray(wh.areas) ? wh.areas : [];
      var items = Array.isArray(d.items) ? d.items : [];
      var areaHtml = areas.map(function (a) {
        var locs = Array.isArray(a.locations) ? a.locations : [];
        var locHtml = locs.map(function (l) {
          var cls = l.status === "OCCUPIED" ? "tag--info" : l.status === "LOCKED" ? "tag--danger" : l.status === "WARNING" ? "tag--warn" : "tag--muted";
          return '<span class="tag ' + cls + '" style="margin:3px 4px 0 0">' + esc((l.location_code || "") + " · " + (l.status || "EMPTY")) + "</span>";
        }).join("");
        return '<div style="margin:6px 0 6px 8px"><strong>' + esc((a.area_code || "") + " " + (a.area_name || "")) + '</strong><div style="margin-top:4px">' + (locHtml || '<span class="panel-note">—</span>') + "</div></div>";
      }).join("");
      var itemRows = items.map(function (it) {
        return (
          "<tr>" +
          '<td class="mono">' + esc(it.material_code || "—") + "</td>" +
          "<td>" + esc(it.material_name || "—") + "</td>" +
          '<td class="mono">' + esc(it.location_id || "—") + "</td>" +
          '<td class="num">' + esc(qty(it.stock_quantity)) + "</td>" +
          '<td class="num">' + esc(qty(it.reserved_quantity)) + "</td>" +
          "<td>" + esc(it.base_uom_name || "—") + "</td>" +
          "<td>" + (Number(it.frozen_flag) === 1 ? '<span class="tag tag--danger">' + esc(t("wmFrozenFlag")) + "</span>" : "") + "</td>" +
          "</tr>"
        );
      }).join("");
      var html =
        '<div class="panel-note" style="margin-bottom:10px">' + esc(warehouseName || ("#" + warehouseId)) + " · " + esc(t("wmTwinAsOf")) + ": " + esc(d.as_of || "") +
        (d.truncated ? ' · <span class="tag tag--warn">' + esc(t("wmTwinTruncated")) + "</span>" : "") + "</div>" +
        '<div style="display:flex;gap:10px;flex-wrap:wrap;margin-bottom:12px">' +
        card(t("wmTwinTotal"), String(wh.total_locations === undefined ? 0 : wh.total_locations)) +
        card(t("wmTwinOccupied"), String(wh.occupied_locations === undefined ? 0 : wh.occupied_locations)) +
        card(t("wmTwinEmpty"), String(wh.empty_locations === undefined ? 0 : wh.empty_locations)) +
        card(t("wmTwinLocked"), String(wh.locked_locations === undefined ? 0 : wh.locked_locations)) +
        card(t("wmTwinWarning"), String(wh.warning_locations === undefined ? 0 : wh.warning_locations)) +
        "</div>" +
        '<h4 style="margin:10px 0 6px">' + esc(t("wmTwinAreas")) + "</h4>" +
        '<div style="margin-bottom:12px">' + (areaHtml || '<div class="empty">' + esc(t("noData")) + "</div>") + "</div>" +
        '<h4 style="margin:10px 0 6px">' + esc(t("wmTwinItems")) + " (" + items.length + ")</h4>" +
        '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) +
        '</th><th>' + esc(t("colLocation")) + '</th><th class="num">' + esc(t("colStockQty")) + '</th><th class="num">' + esc(t("colReservedQty")) +
        "</th><th>" + esc(t("colUnit")) + "</th><th>" + esc(t("colStatus")) + "</th></tr></thead><tbody>" +
        (itemRows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") +
        "</tbody></table></div>";
      root.openModal({
        title: t("wmTwinTitle"),
        size: "xl",
        body: html,
        footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
      });
    } catch (error) {
      root.toast(t("opFailed", { msg: error.message }), "error");
    }
  }

  root.wmOpenAvailability = wmOpenAvailability;
  root.wmOpenTwin = wmOpenTwin;
})();
