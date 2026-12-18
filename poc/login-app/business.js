(function () {
  "use strict";

  // hede_ERP 业务单据页面：采购订单、销售出库、库存台账、库存流水、生产工单。
  // 注册到 hede_ERP.pages；依赖 workspace.js 提供的 api / openModal / confirm / toast 等。
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;
  var tEnum = root.tEnum;
  var can = function (perm) { return root.can ? root.can(perm) : true; };

  var optionsCache = null;
  var purchaseState = { page: 1, keyword: "", status: "" };
  var issueState = { page: 1, keyword: "", status: "" };
  var stockState = { page: 1, keyword: "", warehouseId: "", inStock: false };
  var txState = { page: 1, keyword: "", txType: "" };
  var woState = { page: 1, keyword: "", status: "" };

  // ==================== 共享工具 ====================
  async function fetchOptions(force) {
    if (optionsCache && !force) return optionsCache;
    var body = await api("GET", "/api/v1/erp/common/options");
    optionsCache = body.data || {};
    return optionsCache;
  }

  function todayStr() {
    var d = new Date();
    var pad = function (n) { return n < 10 ? "0" + n : String(n); };
    return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate());
  }

  function toCents(value) {
    var text = String(value === null || value === undefined ? "" : value).trim();
    if (!/^\d+(\.\d{1,2})?$/.test(text)) return NaN;
    var parts = text.split(".");
    return Number(parts[0]) * 100 + Number(((parts[1] || "") + "00").slice(0, 2));
  }

  function isNumber(value) {
    var num = Number(value);
    return isFinite(num) && String(value).trim() !== "";
  }

  function pageHead(title, desc, actionsHtml) {
    return (
      '<div class="page-head"><div><h1>' + esc(title) + "</h1><p>" + esc(desc) + "</p></div>" +
      (actionsHtml ? '<div class="page-head-actions">' + actionsHtml + "</div>" : "") +
      "</div>"
    );
  }

  function fieldHtml(labelText, controlHtml, opts) {
    opts = opts || {};
    return (
      '<label class="field-row' + (opts.full ? " field-row--full" : "") + '">' +
      '<span class="field-label">' + esc(labelText) + (opts.required ? '<span class="req">*</span>' : "") + "</span>" +
      controlHtml +
      (opts.hint ? '<span class="field-hint">' + esc(opts.hint) + "</span>" : "") +
      "</label>"
    );
  }

  function selectHtml(id, options, selectedValue) {
    return (
      '<select class="select" id="' + esc(id) + '">' +
      options
        .map(function (o) {
          return '<option value="' + esc(o.value) + '"' + (String(o.value) === String(selectedValue) ? " selected" : "") + ">" + esc(o.label) + "</option>";
        })
        .join("") +
      "</select>"
    );
  }

  function pagerHtml(prefix, page, pages, total) {
    return (
      '<div class="pager">' +
      "<span>" + esc(t("totalRecords", { n: total })) + "</span>" +
      '<div class="pager-group">' +
      '<button type="button" class="btn btn--sm" id="' + prefix + '-prev"' + (page <= 1 ? " disabled" : "") + ">" + esc(t("prev")) + "</button>" +
      "<span>" + esc(t("pageInfo", { page: page, pages: pages })) + "</span>" +
      '<button type="button" class="btn btn--sm" id="' + prefix + '-next"' + (page >= pages ? " disabled" : "") + ">" + esc(t("next")) + "</button>" +
      "</div></div>"
    );
  }

  function bindPager(container, prefix, state, pages, reload) {
    container.querySelector("#" + prefix + "-prev").addEventListener("click", function () {
      if (state.page > 1) {
        state.page -= 1;
        reload();
      }
    });
    container.querySelector("#" + prefix + "-next").addEventListener("click", function () {
      if (state.page < pages) {
        state.page += 1;
        reload();
      }
    });
  }

  function bindSearch(container, prefix, state, searchId, reload, extra) {
    var input = container.querySelector("#" + searchId);
    var doSearch = function () {
      state.keyword = input.value.trim();
      if (extra) extra(state);
      state.page = 1;
      reload();
    };
    container.querySelector("#" + prefix + "-search-btn").addEventListener("click", doSearch);
    input.addEventListener("keydown", function (event) {
      if (event.key === "Enter") doSearch();
    });
    container.querySelector("#" + prefix + "-reset-btn").addEventListener("click", function () {
      state.keyword = "";
      if (extra) {
        state.status = "";
        state.direction = "";
      }
      state.page = 1;
      reload();
    });
  }

  function formatQty(value) {
    var num = Number(value);
    if (!isFinite(num)) return "—";
    return String(Math.round(num * 1000000) / 1000000);
  }

  function materialOptionsHtml(materials, selectedId) {
    var html = '<option value="">' + esc(t("selectMaterial")) + "</option>";
    materials.forEach(function (m) {
      var value = m.material_id || m.id;
      html +=
        '<option value="' + esc(value) + '"' + (String(value) === String(selectedId) ? " selected" : "") + ">" +
        esc((m.material_code || "") + " · " + (m.material_name || "")) + "</option>";
    });
    return html;
  }

  function entityOptions(list, valueKey, labelFn, placeholder) {
    var out = [{ value: "", label: placeholder }];
    (list || []).forEach(function (item) {
      out.push({ value: item[valueKey], label: labelFn(item) });
    });
    return out;
  }

  // ==================== 采购订单 ====================
  var PURCHASE_TAG = {
    DRAFT: "tag--muted",
    CONFIRMED: "tag--info",
    PARTIALLY_RECEIVED: "tag--warn",
    RECEIVED: "tag--ok",
    CLOSED: "tag--muted",
    CANCELLED: "tag--danger",
  };

  async function renderPurchase(container) {
    var query =
      "?page=" + purchaseState.page + "&pageSize=10" +
      "&keyword=" + encodeURIComponent(purchaseState.keyword) +
      "&status=" + encodeURIComponent(purchaseState.status);
    var body = await api("GET", "/api/v1/erp/pu/orders" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pageSize = Number(data.page_size) || 10;
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (items.length === 0 && total > 0 && purchaseState.page > 1) {
      purchaseState.page = 1;
      return renderPurchase(container);
    }
    var reload = function () { return renderPurchase(container); };

    var rows = items
      .map(function (o) {
        var status = String(o.status || "");
        var tag = PURCHASE_TAG[status] || "tag--muted";
        var actions = '<button type="button" class="btn-link" data-act="detail" data-id="' + esc(o.order_id) + '">' + esc(t("detail")) + "</button>";
        if (status === "DRAFT") {
          if (can("pu:order:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(o.order_id) + '">' + esc(t("edit")) + "</button>";
          if (can("pu:order:confirm")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="confirm" data-id="' + esc(o.order_id) + '">' + esc(tEnum("purchase", "CONFIRMED")) + "</button>";
          if (can("pu:order:cancel")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="cancel" data-id="' + esc(o.order_id) + '">' + esc(tEnum("purchase", "CANCELLED")) + "</button>";
          if (can("pu:order:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(o.order_id) + '">' + esc(t("delete")) + "</button>";
        } else if (status === "CONFIRMED" || status === "PARTIALLY_RECEIVED") {
          if (can("pu:order:receive")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="receive" data-id="' + esc(o.order_id) + '">' + esc(t("receiveConfirm")) + "</button>";
          if (can("pu:order:close")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="close" data-id="' + esc(o.order_id) + '">' + esc(tEnum("purchase", "CLOSED")) + "</button>";
          if (status === "CONFIRMED" && can("pu:order:cancel")) {
            actions += '<button type="button" class="btn-link btn-link--danger" data-act="cancel" data-id="' + esc(o.order_id) + '">' + esc(tEnum("purchase", "CANCELLED")) + "</button>";
          }
        } else if (status === "RECEIVED") {
          if (can("pu:order:close")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="close" data-id="' + esc(o.order_id) + '">' + esc(tEnum("purchase", "CLOSED")) + "</button>";
        }
        return (
          "<tr>" +
          '<td class="mono">' + esc(o.order_no) + "</td>" +
          "<td>" + esc(o.vendor_name || "—") + "</td>" +
          '<td class="num">' + esc(root.formatDate(o.order_date)) + "</td>" +
          '<td class="num">' + esc(root.formatMoney(o.total_amount)) + "</td>" +
          '<td><span class="tag ' + tag + '">' + esc(tEnum("purchase", status)) + "</span></td>" +
          '<td class="actions-cell">' + actions + "</td>" +
          "</tr>"
        );
      })
      .join("");

    var statusOptions = [{ value: "", label: t("allStatus") }].concat(
      ["DRAFT", "CONFIRMED", "PARTIALLY_RECEIVED", "RECEIVED", "CLOSED", "CANCELLED"].map(function (value) {
        return { value: value, label: tEnum("purchase", value) };
      })
    );

    container.innerHTML =
      pageHead(t("purchaseTitle"), t("purchaseDesc"), can("pu:order:add") ? '<button type="button" class="btn btn--primary" id="btn-new-po">' + esc(t("newPurchaseOrder")) + "</button>" : "") +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="po-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(purchaseState.keyword) + '">' +
      selectHtml("po-status", statusOptions, purchaseState.status) +
      '<button type="button" class="btn" id="po-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="po-reset-btn">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colOrderNo")) + "</th><th>" + esc(t("colVendor")) + '</th><th class="num">' + esc(t("colOrderDate")) + "</th>" +
      '<th class="num">' + esc(t("colTotalAmount")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="6" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      pagerHtml("po", purchaseState.page, pages, total) +
      "</section>";

    container.querySelector("#po-status").addEventListener("change", function (event) {
      purchaseState.status = event.target.value;
      purchaseState.page = 1;
      reload();
    });
    bindSearch(container, "po", purchaseState, "po-search", reload);
    bindPager(container, "po", purchaseState, pages, reload);
    var newPoBtn = container.querySelector("#btn-new-po");
    if (newPoBtn) {
      newPoBtn.addEventListener("click", function () {
        openPurchaseEditor(null, reload);
      });
    }

    var byId = {};
    items.forEach(function (o) { byId[String(o.order_id)] = o; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var order = byId[id];
        if (!order) return;
        try {
          if (act === "detail") {
            await openPurchaseDetail(order.order_id);
          } else if (act === "edit") {
            await openPurchaseEditor(order.order_id, reload);
          } else if (act === "receive") {
            await openReceiveModal(order.order_id, reload);
          } else if (act === "confirm") {
            if (!(await root.confirm(t("confirmOrder"), tEnum("purchase", "CONFIRMED")))) return;
            await api("POST", "/api/v1/erp/pu/orders/" + order.order_id + "/confirm");
            root.toast(t("orderConfirmed"), "success");
            await reload();
          } else if (act === "cancel") {
            if (!(await root.confirm(t("confirmCancelOrder"), tEnum("purchase", "CANCELLED"), true))) return;
            await api("POST", "/api/v1/erp/pu/orders/" + order.order_id + "/cancel");
            root.toast(t("orderCancelled"), "success");
            await reload();
          } else if (act === "close") {
            if (!(await root.confirm(t("confirmCloseOrder"), tEnum("purchase", "CLOSED")))) return;
            await api("POST", "/api/v1/erp/pu/orders/" + order.order_id + "/close");
            root.toast(t("orderClosed"), "success");
            await reload();
          } else if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteOrder"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/pu/orders/" + order.order_id);
            root.toast(t("orderDeleted"), "success");
            await reload();
          }
        } catch (error) {
          root.toast(t("opFailed", { msg: error.message }), "error");
        }
      });
    });
  }

  function lineRowsHtml(lines, cols) {
    return lines
      .map(function (line) {
        return (
          "<tr>" +
          cols
            .map(function (col) {
              return '<td class="' + (col.num ? "num" : "") + '">' + col.render(line) + "</td>";
            })
            .join("") +
          "</tr>"
        );
      })
      .join("");
  }

  async function openPurchaseDetail(orderId) {
    var body = await api("GET", "/api/v1/erp/pu/orders/" + orderId);
    var o = body.data || {};
    var status = String(o.status || "");
    var lines = Array.isArray(o.lines) ? o.lines : [];
    var html =
      '<div class="detail-grid">' +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colOrderNo")) + '</span><span class="detail-value mono">' + esc(o.order_no || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value"><span class="tag ' + (PURCHASE_TAG[status] || "tag--muted") + '">' + esc(tEnum("purchase", status)) + "</span></span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colVendor")) + '</span><span class="detail-value">' + esc(o.vendor_name || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colOrderDate")) + '</span><span class="detail-value">' + esc(root.formatDate(o.order_date)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colExpectedDate")) + '</span><span class="detail-value">' + esc(o.expected_arrival_date ? root.formatDate(o.expected_arrival_date) : "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colRemark")) + '</span><span class="detail-value">' + esc(o.remark || "—") + "</span></div>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colSpec")) + "</th>" +
      '<th class="num">' + esc(t("colQuantity")) + '</th><th class="num">' + esc(t("colReceivedQty")) + "</th>" +
      '<th class="num">' + esc(t("colUnitPrice")) + '</th><th class="num">' + esc(t("colLineAmount")) + "</th>" +
      "<th>" + esc(t("colReceiveStatus")) + "</th>" +
      "</tr></thead><tbody>" +
      (lines.length
        ? lineRowsHtml(lines, [
            { render: function (l) { return esc(l.material_code || "—"); } },
            { render: function (l) { return esc(l.material_name || "—") + (l.material_spec ? ' <span class="cell-null">' + esc(l.material_spec) + "</span>" : ""); } },
            { render: function (l) { return esc(l.unit || "—"); } },
            { num: true, render: function (l) { return esc(formatQty(l.order_quantity)); } },
            { num: true, render: function (l) { return esc(formatQty(l.received_quantity)); } },
            { num: true, render: function (l) { return esc(root.formatMoney(l.unit_price)); } },
            { num: true, render: function (l) { return esc(root.formatMoney(l.line_amount)); } },
            { render: function (l) { return '<span class="tag ' + (l.receive_status === "FULL_RECEIVED" ? "tag--ok" : l.receive_status === "PARTIAL_RECEIVED" ? "tag--warn" : "tag--muted") + '">' + esc(tEnum("receive", l.receive_status)) + "</span>"; } },
          ])
        : '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>";
    root.openModal({ title: t("purchaseTitle") + " · " + (o.order_no || ""), size: "lg", body: html, footer: [{ label: t("close"), onClick: function (h) { h.close(); } }] });
  }

  async function openPurchaseEditor(orderId, onDone) {
    var options = await fetchOptions(true);
    var isEdit = !!orderId;
    var order = null;
    if (isEdit) {
      var res = await api("GET", "/api/v1/erp/pu/orders/" + orderId);
      order = res.data || {};
    }
    var materials = options.materials || [];
    var vendors = options.vendors || [];
    var lines = [];
    if (order && Array.isArray(order.lines)) {
      lines = order.lines.map(function (l) {
        return {
          materialId: String(l.material_id || ""),
          quantity: formatQty(l.order_quantity),
          unitPrice: l.unit_price === null || l.unit_price === undefined ? "" : String(Number(l.unit_price)),
        };
      });
    }
    if (!lines.length) lines = [{ materialId: "", quantity: "1", unitPrice: "" }];

    var vendorSelect = selectHtml(
      "po-vendor",
      entityOptions(vendors, "vendor_id", function (v) { return (v.vendor_code ? v.vendor_code + " · " : "") + (v.vendor_name || v.vendor_id); }, t("selectVendor")),
      order ? order.vendor_id : ""
    );
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formVendor"), vendorSelect, { required: true }) +
      fieldHtml(t("formOrderDate"), '<input class="input" type="date" id="po-date" value="' + esc(order && order.order_date ? String(order.order_date).slice(0, 10) : todayStr()) + '">', { required: true }) +
      fieldHtml(t("formExpectedDate"), '<input class="input" type="date" id="po-expected" value="' + esc(order && order.expected_arrival_date ? String(order.expected_arrival_date).slice(0, 10) : "") + '">') +
      fieldHtml(t("formRemark"), '<input class="input" id="po-remark" value="' + esc(order ? order.remark || "" : "") + '">', { full: true }) +
      "</div>" +
      '<div class="modal-subhead"><h4 class="panel-title">' + esc(t("orderLines")) + '</h4><button type="button" class="btn btn--sm" id="po-add-line">' + esc(t("addRow")) + "</button></div>" +
      '<div class="table-wrap"><table class="lines-table"><thead><tr>' +
      '<th class="num">#</th><th>' + esc(t("formMaterial")) + '</th><th class="num">' + esc(t("colQuantity")) + '</th><th class="num">' + esc(t("colUnitPrice")) + '</th><th class="num">' + esc(t("colLineAmount")) + "</th><th></th>" +
      '</tr></thead><tbody id="po-lines-body"></tbody></table></div>' +
      '<div class="voucher-totals"><span>' + esc(t("colTotalAmount")) + ': <strong id="po-total">0.00</strong></span></div>' +
      '<p class="modal-error" id="po-error"></p>';

    function lineAmountCents(line) {
      var qty = Number(line.quantity);
      var price = toCents(line.unitPrice);
      if (!isFinite(qty) || qty <= 0 || isNaN(price)) return 0;
      return Math.round(qty * price);
    }

    function renderLines() {
      var tbody = modal.body.querySelector("#po-lines-body");
      tbody.innerHTML = lines
        .map(function (line, index) {
          return (
            '<tr data-line="' + index + '">' +
            '<td class="num">' + (index + 1) + "</td>" +
            '<td class="col-account"><select class="select po-line-material">' + materialOptionsHtml(materials, line.materialId) + "</select></td>" +
            '<td class="col-amount"><input class="input input--num po-line-qty" inputmode="decimal" value="' + esc(line.quantity) + '"></td>' +
            '<td class="col-amount"><input class="input input--num po-line-price" inputmode="decimal" placeholder="0.00" value="' + esc(line.unitPrice) + '"></td>' +
            '<td class="num po-line-amount">' + esc(root.formatMoney(lineAmountCents(line) / 100)) + "</td>" +
            '<td><button type="button" class="btn-link btn-link--danger po-line-remove" aria-label="' + esc(t("delete")) + '">×</button></td>' +
            "</tr>"
          );
        })
        .join("");
      Array.prototype.forEach.call(tbody.querySelectorAll("tr"), function (tr, i) {
        var sel = tr.querySelector(".po-line-material");
        var qty = tr.querySelector(".po-line-qty");
        var price = tr.querySelector(".po-line-price");
        sel.addEventListener("change", function () {
          lines[i].materialId = sel.value;
          var m = materials.filter(function (item) { return String(item.material_id) === String(sel.value); })[0];
          if (m && (price.value.trim() === "" || price.value.trim() === "0") && m.reference_price !== null && m.reference_price !== undefined) {
            price.value = String(Number(m.reference_price));
            lines[i].unitPrice = price.value;
          }
          refreshTotals();
        });
        qty.addEventListener("input", function () { lines[i].quantity = qty.value; refreshTotals(); });
        price.addEventListener("input", function () { lines[i].unitPrice = price.value; refreshTotals(); });
        tr.querySelector(".po-line-remove").addEventListener("click", function () {
          if (lines.length <= 1) lines[0] = { materialId: "", quantity: "1", unitPrice: "" };
          else lines.splice(i, 1);
          renderLines();
        });
      });
      refreshTotals();
    }

    function refreshTotals() {
      var total = 0;
      Array.prototype.forEach.call(modal.body.querySelectorAll("#po-lines-body tr"), function (tr, i) {
        var cents = lineAmountCents(lines[i]);
        total += cents;
        tr.querySelector(".po-line-amount").textContent = root.formatMoney(cents / 100);
      });
      modal.body.querySelector("#po-total").textContent = (total / 100).toFixed(2);
    }

    var modal = root.openModal({
      title: isEdit ? t("editPurchaseOrder") : t("newPurchaseOrder"),
      size: "xl",
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "po-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#po-error");
            errEl.textContent = "";
            var vendorId = h.body.querySelector("#po-vendor").value;
            if (!vendorId) { errEl.textContent = t("requiredField", { field: t("formVendor") }); return; }
            var cleanLines = [];
            for (var i = 0; i < lines.length; i++) {
              var line = lines[i];
              if (!line.materialId && String(line.unitPrice).trim() === "") continue;
              if (!line.materialId || !isNumber(line.quantity) || Number(line.quantity) <= 0) { errEl.textContent = t("requiredField", { field: t("formMaterial") + " / " + t("colQuantity") }); return; }
              if (String(line.unitPrice).trim() !== "" && isNaN(toCents(line.unitPrice))) { errEl.textContent = t("requiredField", { field: t("colUnitPrice") }); return; }
              var item = { materialId: String(line.materialId), quantity: String(line.quantity).trim() };
              if (String(line.unitPrice).trim() !== "") item.unitPrice = String(line.unitPrice).trim();
              cleanLines.push(item);
            }
            if (!cleanLines.length) { errEl.textContent = t("requiredField", { field: t("orderLines") }); return; }
            var payload = {
              vendorId: vendorId,
              orderDate: h.body.querySelector("#po-date").value,
              expectedArrivalDate: h.body.querySelector("#po-expected").value,
              remark: h.body.querySelector("#po-remark").value.trim(),
              lines: cleanLines,
            };
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/pu/orders/" + orderId, payload);
              else await api("POST", "/api/v1/erp/pu/orders", payload);
              root.toast(t("orderSaved"), "success");
              h.close();
              await onDone();
            } catch (error) {
              errEl.textContent = error.message;
            } finally {
              btn.disabled = false;
            }
          },
        },
      ],
    });
    modal.body.querySelector("#po-add-line").addEventListener("click", function () {
      lines.push({ materialId: "", quantity: "1", unitPrice: "" });
      renderLines();
    });
    renderLines();
  }

  async function openReceiveModal(orderId, onDone) {
    var options = await fetchOptions(true);
    var res = await api("GET", "/api/v1/erp/pu/orders/" + orderId);
    var order = res.data || {};
    var remaining = (order.lines || []).filter(function (l) {
      return Number(l.order_quantity) - Number(l.received_quantity || 0) > 0.0000001;
    });
    if (!remaining.length) {
      root.toast(t("noData"), "error");
      return;
    }
    var warehouses = options.warehouses || [];
    var rowsHtml = remaining
      .map(function (l) {
        var remain = Math.round((Number(l.order_quantity) - Number(l.received_quantity || 0)) * 1000000) / 1000000;
        return (
          '<tr data-line-id="' + esc(l.line_id) + '" data-remain="' + remain + '">' +
          '<td class="mono">' + esc(l.material_code || "—") + "</td>" +
          "<td>" + esc(l.material_name || "—") + "</td>" +
          '<td class="num">' + esc(formatQty(remain)) + "</td>" +
          '<td class="col-amount"><input class="input input--num rc-qty" inputmode="decimal" value="' + esc(formatQty(remain)) + '"></td>' +
          "</tr>"
        );
      })
      .join("");
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("receiveWarehouse"), selectHtml("rc-warehouse", entityOptions(warehouses, "warehouse_id", function (w) { return (w.warehouse_code ? w.warehouse_code + " · " : "") + (w.warehouse_name || w.warehouse_id); }, t("selectWarehouse")), warehouses.length ? warehouses[0].warehouse_id : ""), { required: true, full: true }) +
      "</div>" +
      '<div class="modal-subhead"><h4 class="panel-title">' + esc(t("orderLines")) + " · " + esc(order.order_no || "") + "</h4></div>" +
      '<div class="table-wrap"><table class="lines-table"><thead><tr>' +
      "<th>" + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + '</th><th class="num">' + esc(t("receiveRemain")) + '</th><th class="num">' + esc(t("receiveQty")) + "</th>" +
      "</tr></thead><tbody>" + rowsHtml + "</tbody></table></div>" +
      '<p class="modal-error" id="rc-error"></p>';

    root.openModal({
      title: t("receiveTitle") + " · " + (order.order_no || ""),
      size: "lg",
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("receiveConfirm"),
          kind: "primary",
          id: "rc-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#rc-error");
            errEl.textContent = "";
            var payloadLines = [];
            Array.prototype.forEach.call(h.body.querySelectorAll("tbody tr"), function (tr) {
              var raw = tr.querySelector(".rc-qty").value.trim();
              if (raw === "" || Number(raw) <= 0) return;
              payloadLines.push({ lineId: tr.getAttribute("data-line-id"), quantity: raw });
            });
            if (!payloadLines.length) {
              errEl.textContent = t("receiveNone");
              return;
            }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/pu/orders/" + orderId + "/receive", {
                warehouseId: h.body.querySelector("#rc-warehouse").value,
                lines: payloadLines,
              });
              root.toast(t("receiveSaved"), "success");
              h.close();
              await onDone();
            } catch (error) {
              errEl.textContent = error.message;
            } finally {
              btn.disabled = false;
            }
          },
        },
      ],
    });
  }

  // ==================== 销售出库 ====================
  var ISSUE_TAG = { DRAFT: "tag--muted", CONFIRMED: "tag--info", COMPLETED: "tag--ok", CANCELLED: "tag--danger" };

  async function renderSalesIssue(container) {
    var query =
      "?page=" + issueState.page + "&pageSize=10" +
      "&keyword=" + encodeURIComponent(issueState.keyword) +
      "&status=" + encodeURIComponent(issueState.status);
    var body = await api("GET", "/api/v1/erp/wm/sales-issues" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pageSize = Number(data.page_size) || 10;
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (items.length === 0 && total > 0 && issueState.page > 1) {
      issueState.page = 1;
      return renderSalesIssue(container);
    }
    var reload = function () { return renderSalesIssue(container); };

    var rows = items
      .map(function (o) {
        var status = String(o.status || "");
        var tag = ISSUE_TAG[status] || "tag--muted";
        var actions = '<button type="button" class="btn-link" data-act="detail" data-id="' + esc(o.issue_id) + '">' + esc(t("detail")) + "</button>";
        if (status === "DRAFT") {
          if (can("erp:issue:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(o.issue_id) + '">' + esc(t("edit")) + "</button>";
          if (can("erp:issue:confirm")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="confirm" data-id="' + esc(o.issue_id) + '">' + esc(tEnum("issue", "CONFIRMED")) + "</button>";
          if (can("erp:issue:cancel")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="cancel" data-id="' + esc(o.issue_id) + '">' + esc(tEnum("issue", "CANCELLED")) + "</button>";
          if (can("erp:issue:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(o.issue_id) + '">' + esc(t("delete")) + "</button>";
        } else if (status === "CONFIRMED") {
          if (can("erp:issue:complete")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="complete" data-id="' + esc(o.issue_id) + '">' + esc(tEnum("issue", "COMPLETED")) + "</button>";
        }
        return (
          "<tr>" +
          '<td class="mono">' + esc(o.issue_code) + "</td>" +
          "<td>" + esc(o.so_no || "—") + "</td>" +
          "<td>" + esc(o.client_name || "—") + "</td>" +
          "<td>" + esc(o.warehouse_name || "—") + "</td>" +
          '<td class="num">' + esc(root.formatDate(o.issue_date)) + "</td>" +
          '<td class="num">' + esc(root.formatMoney(o.total_amount)) + "</td>" +
          '<td><span class="tag ' + tag + '">' + esc(tEnum("issue", status)) + "</span></td>" +
          '<td class="actions-cell">' + actions + "</td>" +
          "</tr>"
        );
      })
      .join("");

    var statusOptions = [{ value: "", label: t("allStatus") }].concat(
      ["DRAFT", "CONFIRMED", "COMPLETED", "CANCELLED"].map(function (value) {
        return { value: value, label: tEnum("issue", value) };
      })
    );
    container.innerHTML =
      pageHead(t("salesIssueTitle"), t("salesIssueDesc"), can("erp:issue:add") ? '<button type="button" class="btn btn--primary" id="btn-new-issue">' + esc(t("newIssue")) + "</button>" : "") +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="issue-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(issueState.keyword) + '">' +
      selectHtml("issue-status", statusOptions, issueState.status) +
      '<button type="button" class="btn" id="issue-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="issue-reset-btn">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colIssueNo")) + "</th><th>" + esc(t("colSoNo")) + "</th><th>" + esc(t("colCustomer")) + "</th><th>" + esc(t("colWarehouse")) + "</th>" +
      '<th class="num">' + esc(t("colIssueDate")) + '</th><th class="num">' + esc(t("colTotalAmount")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      pagerHtml("issue", issueState.page, pages, total) +
      "</section>";

    container.querySelector("#issue-status").addEventListener("change", function (event) {
      issueState.status = event.target.value;
      issueState.page = 1;
      reload();
    });
    bindSearch(container, "issue", issueState, "issue-search", reload);
    bindPager(container, "issue", issueState, pages, reload);
    var newIssueBtn = container.querySelector("#btn-new-issue");
    if (newIssueBtn) {
      newIssueBtn.addEventListener("click", function () {
        openIssueEditor(null, reload);
      });
    }

    var byId = {};
    items.forEach(function (o) { byId[String(o.issue_id)] = o; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var issue = byId[id];
        if (!issue) return;
        try {
          if (act === "detail") {
            await openIssueDetail(issue.issue_id);
          } else if (act === "edit") {
            await openIssueEditor(issue.issue_id, reload);
          } else if (act === "confirm") {
            if (!(await root.confirm(t("issueConfirmMsg"), tEnum("issue", "CONFIRMED")))) return;
            await api("POST", "/api/v1/erp/wm/sales-issues/" + issue.issue_id + "/confirm");
            root.toast(t("issueConfirmed"), "success");
            await reload();
          } else if (act === "complete") {
            if (!(await root.confirm(t("issueCompleteMsg"), tEnum("issue", "COMPLETED")))) return;
            await api("POST", "/api/v1/erp/wm/sales-issues/" + issue.issue_id + "/complete");
            root.toast(t("issueCompleted"), "success");
            await reload();
          } else if (act === "cancel") {
            if (!(await root.confirm(t("issueCancelMsg"), tEnum("issue", "CANCELLED"), true))) return;
            await api("POST", "/api/v1/erp/wm/sales-issues/" + issue.issue_id + "/cancel");
            root.toast(t("issueCancelled"), "success");
            await reload();
          } else if (act === "delete") {
            if (!(await root.confirm(t("issueDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/sales-issues/" + issue.issue_id);
            root.toast(t("issueDeleted"), "success");
            await reload();
          }
        } catch (error) {
          root.toast(t("opFailed", { msg: error.message }), "error");
        }
      });
    });
  }

  async function openIssueDetail(issueId) {
    var body = await api("GET", "/api/v1/erp/wm/sales-issues/" + issueId);
    var o = body.data || {};
    var status = String(o.status || "");
    var lines = Array.isArray(o.lines) ? o.lines : [];
    var html =
      '<div class="detail-grid">' +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colIssueNo")) + '</span><span class="detail-value mono">' + esc(o.issue_code || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value"><span class="tag ' + (ISSUE_TAG[status] || "tag--muted") + '">' + esc(tEnum("issue", status)) + "</span></span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colSoNo")) + '</span><span class="detail-value">' + esc(o.so_no || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colCustomer")) + '</span><span class="detail-value">' + esc(o.client_name || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colWarehouse")) + '</span><span class="detail-value">' + esc(o.warehouse_name || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colIssueDate")) + '</span><span class="detail-value">' + esc(root.formatDate(o.issue_date)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colRemark")) + '</span><span class="detail-value">' + esc(o.remark || "—") + "</span></div>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      '<th class="num">#</th><th>' + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colSpec")) + "</th>" +
      '<th class="num">' + esc(t("colQuantity")) + '</th><th class="num">' + esc(t("colUnitPrice")) + '</th><th class="num">' + esc(t("colLineAmount")) + "</th>" +
      "</tr></thead><tbody>" +
      (lines.length
        ? lineRowsHtml(lines, [
            { num: true, render: function (l) { return esc(l.line_no || "—"); } },
            { render: function (l) { return esc(l.material_code || "—"); } },
            { render: function (l) { return esc(l.material_name || "—"); } },
            { render: function (l) { return esc(l.material_spec || "—"); } },
            { num: true, render: function (l) { return esc(formatQty(l.quantity_issue)); } },
            { num: true, render: function (l) { return esc(root.formatMoney(l.unit_price)); } },
            { num: true, render: function (l) { return esc(root.formatMoney(l.line_amount)); } },
          ])
        : '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>";
    root.openModal({ title: t("salesIssueTitle") + " · " + (o.issue_code || ""), size: "lg", body: html, footer: [{ label: t("close"), onClick: function (h) { h.close(); } }] });
  }

  async function openIssueEditor(issueId, onDone) {
    var options = await fetchOptions(true);
    var isEdit = !!issueId;
    var issue = null;
    if (isEdit) {
      var res = await api("GET", "/api/v1/erp/wm/sales-issues/" + issueId);
      issue = res.data || {};
    }
    var materials = options.materials || [];
    var clients = options.clients || [];
    var warehouses = options.warehouses || [];
    var lines = [];
    if (issue && Array.isArray(issue.lines)) {
      lines = issue.lines.map(function (l) {
        return {
          materialId: String(l.material_id || ""),
          quantity: formatQty(l.quantity_issue),
          unitPrice: l.unit_price === null || l.unit_price === undefined ? "" : String(Number(l.unit_price)),
        };
      });
    }
    if (!lines.length) lines = [{ materialId: "", quantity: "1", unitPrice: "" }];

    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formClient"), selectHtml("is-client", entityOptions(clients, "client_id", function (c) { return (c.client_code ? c.client_code + " · " : "") + (c.client_name || c.client_id); }, t("selectClient")), issue ? issue.client_id : ""), { required: true }) +
      fieldHtml(t("formWarehouse"), selectHtml("is-warehouse", entityOptions(warehouses, "warehouse_id", function (w) { return (w.warehouse_code ? w.warehouse_code + " · " : "") + (w.warehouse_name || w.warehouse_id); }, t("selectWarehouse")), issue ? issue.warehouse_id : warehouses.length ? warehouses[0].warehouse_id : ""), { required: true }) +
      fieldHtml(t("formSoNo"), '<input class="input" id="is-sono" value="' + esc(issue ? issue.so_no || "" : "") + '">') +
      fieldHtml(t("formDate"), '<input class="input" type="date" id="is-date" value="' + esc(issue && issue.issue_date ? String(issue.issue_date).slice(0, 10) : todayStr()) + '">', { required: true }) +
      fieldHtml(t("formRemark"), '<input class="input" id="is-remark" value="' + esc(issue ? issue.remark || "" : "") + '">', { full: true }) +
      "</div>" +
      '<div class="modal-subhead"><h4 class="panel-title">' + esc(t("detailLines")) + '</h4><button type="button" class="btn btn--sm" id="is-add-line">' + esc(t("addRow")) + "</button></div>" +
      '<div class="table-wrap"><table class="lines-table"><thead><tr>' +
      '<th class="num">#</th><th>' + esc(t("formMaterial")) + '</th><th class="num">' + esc(t("colQuantity")) + '</th><th class="num">' + esc(t("colUnitPrice")) + '</th><th class="num">' + esc(t("colLineAmount")) + "</th><th></th>" +
      '</tr></thead><tbody id="is-lines-body"></tbody></table></div>' +
      '<div class="voucher-totals"><span>' + esc(t("colTotalAmount")) + ': <strong id="is-total">0.00</strong></span></div>' +
      '<p class="modal-error" id="is-error"></p>';

    function lineAmountCents(line) {
      var qty = Number(line.quantity);
      var price = toCents(line.unitPrice);
      if (!isFinite(qty) || qty <= 0 || isNaN(price)) return 0;
      return Math.round(qty * price);
    }

    function renderLines() {
      var tbody = modal.body.querySelector("#is-lines-body");
      tbody.innerHTML = lines
        .map(function (line, index) {
          return (
            '<tr data-line="' + index + '">' +
            '<td class="num">' + (index + 1) + "</td>" +
            '<td class="col-account"><select class="select is-line-material">' + materialOptionsHtml(materials, line.materialId) + "</select></td>" +
            '<td class="col-amount"><input class="input input--num is-line-qty" inputmode="decimal" value="' + esc(line.quantity) + '"></td>' +
            '<td class="col-amount"><input class="input input--num is-line-price" inputmode="decimal" placeholder="0.00" value="' + esc(line.unitPrice) + '"></td>' +
            '<td class="num is-line-amount">' + esc(root.formatMoney(lineAmountCents(line) / 100)) + "</td>" +
            '<td><button type="button" class="btn-link btn-link--danger is-line-remove" aria-label="' + esc(t("delete")) + '">×</button></td>' +
            "</tr>"
          );
        })
        .join("");
      Array.prototype.forEach.call(tbody.querySelectorAll("tr"), function (tr, i) {
        var sel = tr.querySelector(".is-line-material");
        var qty = tr.querySelector(".is-line-qty");
        var price = tr.querySelector(".is-line-price");
        sel.addEventListener("change", function () {
          lines[i].materialId = sel.value;
          var m = materials.filter(function (item) { return String(item.material_id) === String(sel.value); })[0];
          if (m && (price.value.trim() === "" || price.value.trim() === "0") && m.reference_price !== null && m.reference_price !== undefined) {
            price.value = String(Number(m.reference_price));
            lines[i].unitPrice = price.value;
          }
          refreshTotals();
        });
        qty.addEventListener("input", function () { lines[i].quantity = qty.value; refreshTotals(); });
        price.addEventListener("input", function () { lines[i].unitPrice = price.value; refreshTotals(); });
        tr.querySelector(".is-line-remove").addEventListener("click", function () {
          if (lines.length <= 1) lines[0] = { materialId: "", quantity: "1", unitPrice: "" };
          else lines.splice(i, 1);
          renderLines();
        });
      });
      refreshTotals();
    }

    function refreshTotals() {
      var total = 0;
      Array.prototype.forEach.call(modal.body.querySelectorAll("#is-lines-body tr"), function (tr, i) {
        var cents = lineAmountCents(lines[i]);
        total += cents;
        tr.querySelector(".is-line-amount").textContent = root.formatMoney(cents / 100);
      });
      modal.body.querySelector("#is-total").textContent = (total / 100).toFixed(2);
    }

    var modal = root.openModal({
      title: isEdit ? t("editIssue") : t("newIssue"),
      size: "xl",
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "is-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#is-error");
            errEl.textContent = "";
            var clientId = h.body.querySelector("#is-client").value;
            var warehouseId = h.body.querySelector("#is-warehouse").value;
            if (!clientId) { errEl.textContent = t("requiredField", { field: t("formClient") }); return; }
            if (!warehouseId) { errEl.textContent = t("requiredField", { field: t("formWarehouse") }); return; }
            var cleanLines = [];
            for (var i = 0; i < lines.length; i++) {
              var line = lines[i];
              if (!line.materialId && String(line.unitPrice).trim() === "") continue;
              if (!line.materialId || !isNumber(line.quantity) || Number(line.quantity) <= 0) { errEl.textContent = t("requiredField", { field: t("formMaterial") + " / " + t("colQuantity") }); return; }
              if (String(line.unitPrice).trim() !== "" && isNaN(toCents(line.unitPrice))) { errEl.textContent = t("requiredField", { field: t("colUnitPrice") }); return; }
              var item = { materialId: String(line.materialId), quantity: String(line.quantity).trim() };
              if (String(line.unitPrice).trim() !== "") item.unitPrice = String(line.unitPrice).trim();
              cleanLines.push(item);
            }
            if (!cleanLines.length) { errEl.textContent = t("requiredField", { field: t("detailLines") }); return; }
            var payload = {
              clientId: clientId,
              warehouseId: warehouseId,
              soNo: h.body.querySelector("#is-sono").value.trim(),
              issueDate: h.body.querySelector("#is-date").value,
              remark: h.body.querySelector("#is-remark").value.trim(),
              lines: cleanLines,
            };
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/wm/sales-issues/" + issueId, payload);
              else await api("POST", "/api/v1/erp/wm/sales-issues", payload);
              root.toast(t("issueSaved"), "success");
              h.close();
              await onDone();
            } catch (error) {
              errEl.textContent = error.message;
            } finally {
              btn.disabled = false;
            }
          },
        },
      ],
    });
    modal.body.querySelector("#is-add-line").addEventListener("click", function () {
      lines.push({ materialId: "", quantity: "1", unitPrice: "" });
      renderLines();
    });
    renderLines();
  }

  // ==================== 库存台账 ====================
  async function renderStock(container) {
    var options = await fetchOptions();
    var warehouses = options.warehouses || [];
    var query =
      "?page=" + stockState.page + "&pageSize=15" +
      "&keyword=" + encodeURIComponent(stockState.keyword) +
      (stockState.warehouseId ? "&warehouseId=" + encodeURIComponent(stockState.warehouseId) : "") +
      (stockState.inStock ? "&inStock=1" : "");
    var body = await api("GET", "/api/v1/erp/wm/stock" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pageSize = Number(data.page_size) || 15;
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (items.length === 0 && total > 0 && stockState.page > 1) {
      stockState.page = 1;
      return renderStock(container);
    }
    var reload = function () { return renderStock(container); };

    var rows = items
      .map(function (s) {
        return (
          "<tr>" +
          '<td class="mono">' + esc(s.material_code || "—") + "</td>" +
          "<td>" + esc(s.material_name || "—") + "</td>" +
          "<td>" + esc(s.material_spec || "—") + "</td>" +
          "<td>" + esc(s.warehouse_name || "—") + "</td>" +
          '<td class="mono">' + esc(s.location_code || "—") + "</td>" +
          '<td class="num">' + esc(formatQty(s.stock_quantity)) + "</td>" +
          '<td class="num">' + esc(formatQty(s.reserved_quantity)) + "</td>" +
          '<td class="num">' + esc(formatQty(s.available_quantity)) + "</td>" +
          "<td>" + esc(s.base_uom_name || "—") + "</td>" +
          "</tr>"
        );
      })
      .join("");

    var warehouseOptions = [{ value: "", label: t("allLabel") }].concat(
      warehouses.map(function (w) {
        return { value: w.warehouse_id, label: (w.warehouse_code ? w.warehouse_code + " · " : "") + (w.warehouse_name || w.warehouse_id) };
      })
    );

    container.innerHTML =
      pageHead(t("stockTitle"), t("stockDesc")) +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="stock-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(stockState.keyword) + '">' +
      selectHtml("stock-warehouse", warehouseOptions, stockState.warehouseId) +
      '<label class="checkbox-line"><input type="checkbox" id="stock-instock"' + (stockState.inStock ? " checked" : "") + "><span>" + esc(t("onlyInStock")) + "</span></label>" +
      '<button type="button" class="btn" id="stock-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="stock-reset-btn">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colSpec")) + "</th><th>" + esc(t("colWarehouse")) + "</th>" +
      "<th>" + esc(t("colLocation")) + '</th><th class="num">' + esc(t("colStockQty")) + '</th><th class="num">' + esc(t("colReservedQty")) + '</th><th class="num">' + esc(t("colAvailableQty")) + "</th><th>" + esc(t("colUnit")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      pagerHtml("stock", stockState.page, pages, total) +
      "</section>";

    container.querySelector("#stock-warehouse").addEventListener("change", function (event) {
      stockState.warehouseId = event.target.value;
      stockState.page = 1;
      reload();
    });
    container.querySelector("#stock-instock").addEventListener("change", function (event) {
      stockState.inStock = event.target.checked;
      stockState.page = 1;
      reload();
    });
    bindSearch(container, "stock", stockState, "stock-search", reload);
    bindPager(container, "stock", stockState, pages, reload);
    container.querySelector("#stock-reset-btn").addEventListener("click", function () {
      stockState.keyword = "";
      stockState.warehouseId = "";
      stockState.inStock = false;
      stockState.page = 1;
      reload();
    });
  }

  // ==================== 库存流水 ====================
  async function renderStockTx(container) {
    var options = await fetchOptions();
    var txTypes = (options.stockTxTypes || []).map(function (item) { return item.tx_type; }).filter(Boolean);
    var query =
      "?page=" + txState.page + "&pageSize=15" +
      "&keyword=" + encodeURIComponent(txState.keyword) +
      "&txType=" + encodeURIComponent(txState.txType);
    var body = await api("GET", "/api/v1/erp/wm/stock-tx" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pageSize = Number(data.page_size) || 15;
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (items.length === 0 && total > 0 && txState.page > 1) {
      txState.page = 1;
      return renderStockTx(container);
    }
    var reload = function () { return renderStockTx(container); };

    var rows = items
      .map(function (x) {
        var flag = Number(x.tx_flag) < 0 ? -1 : 1;
        var qty = Number(x.tx_quantity) || 0;
        var cls = flag < 0 ? "tag--danger" : "tag--ok";
        var sign = flag < 0 ? "-" : "+";
        return (
          "<tr>" +
          '<td class="num">' + esc(root.formatDateTime(x.tx_date)) + "</td>" +
          '<td><span class="tag tag--muted">' + esc(x.tx_type || "—") + "</span></td>" +
          '<td class="mono">' + esc(x.material_code || "—") + "</td>" +
          "<td>" + esc(x.material_name || "—") + "</td>" +
          "<td>" + esc(x.warehouse_name || "—") + "</td>" +
          '<td class="mono">' + esc(x.source_doc_code || "—") + "</td>" +
          '<td class="num"><span class="tag ' + cls + '">' + sign + esc(formatQty(Math.abs(qty))) + "</span></td>" +
          '<td class="num">' + esc(formatQty(x.before_quantity)) + "</td>" +
          '<td class="num">' + esc(formatQty(x.after_quantity)) + "</td>" +
          "</tr>"
        );
      })
      .join("");

    var typeOptions = [{ value: "", label: t("allTxTypes") }].concat(
      txTypes.map(function (value) { return { value: value, label: value }; })
    );

    container.innerHTML =
      pageHead(t("stockTxTitle"), t("stockTxDesc")) +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="tx-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(txState.keyword) + '">' +
      selectHtml("tx-type", typeOptions, txState.txType) +
      '<button type="button" class="btn" id="tx-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="tx-reset-btn">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      '<th class="num">' + esc(t("colTxDate")) + "</th><th>" + esc(t("colTxType")) + "</th><th>" + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th>" +
      "<th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("colSourceDoc")) + '</th><th class="num">' + esc(t("colTxQty")) + '</th><th class="num">' + esc(t("colBeforeQty")) + '</th><th class="num">' + esc(t("colAfterQty")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      pagerHtml("tx", txState.page, pages, total) +
      "</section>";

    container.querySelector("#tx-type").addEventListener("change", function (event) {
      txState.txType = event.target.value;
      txState.page = 1;
      reload();
    });
    bindSearch(container, "tx", txState, "tx-search", reload);
    bindPager(container, "tx", txState, pages, reload);
    container.querySelector("#tx-reset-btn").addEventListener("click", function () {
      txState.keyword = "";
      txState.txType = "";
      txState.page = 1;
      reload();
    });
  }

  // ==================== 生产工单 ====================
  var WO_TAG = {
    CREATED: "tag--muted",
    RELEASED: "tag--info",
    IN_PROGRESS: "tag--warn",
    COMPLETED: "tag--ok",
    CLOSED: "tag--muted",
    CANCELLED: "tag--danger",
  };

  async function renderWorkOrders(container) {
    var query =
      "?page=" + woState.page + "&pageSize=10" +
      "&keyword=" + encodeURIComponent(woState.keyword) +
      "&status=" + encodeURIComponent(woState.status);
    var body = await api("GET", "/api/v1/erp/prd/work-orders" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pageSize = Number(data.page_size) || 10;
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (items.length === 0 && total > 0 && woState.page > 1) {
      woState.page = 1;
      return renderWorkOrders(container);
    }
    var reload = function () { return renderWorkOrders(container); };

    var rows = items
      .map(function (w) {
        var status = String(w.wo_status || "");
        var tag = WO_TAG[status] || "tag--muted";
        var actions = '<button type="button" class="btn-link" data-act="detail" data-id="' + esc(w.wo_id) + '">' + esc(t("detail")) + "</button>";
        if (status === "CREATED") {
          if (can("prd:wo:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(w.wo_id) + '">' + esc(t("edit")) + "</button>";
          if (can("prd:wo:release")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="release" data-id="' + esc(w.wo_id) + '">' + esc(tEnum("wo", "RELEASED")) + "</button>";
          if (can("prd:wo:cancel")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="cancel" data-id="' + esc(w.wo_id) + '">' + esc(tEnum("wo", "CANCELLED")) + "</button>";
          if (can("prd:wo:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(w.wo_id) + '">' + esc(t("delete")) + "</button>";
        } else if (status === "RELEASED") {
          if (can("prd:wo:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(w.wo_id) + '">' + esc(t("edit")) + "</button>";
          if (can("prd:wo:start")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="start" data-id="' + esc(w.wo_id) + '">' + esc(tEnum("wo", "IN_PROGRESS")) + "</button>";
          if (can("prd:wo:complete")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="complete" data-id="' + esc(w.wo_id) + '">' + esc(tEnum("wo", "COMPLETED")) + "</button>";
        } else if (status === "IN_PROGRESS") {
          if (can("prd:wo:complete")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="complete" data-id="' + esc(w.wo_id) + '">' + esc(tEnum("wo", "COMPLETED")) + "</button>";
        } else if (status === "COMPLETED") {
          if (can("prd:wo:close")) actions += '<button type="button" class="btn-link" data-act="close" data-id="' + esc(w.wo_id) + '">' + esc(tEnum("wo", "CLOSED")) + "</button>";
        }
        return (
          "<tr>" +
          '<td class="mono">' + esc(w.wo_no) + "</td>" +
          "<td>" + esc(w.material_name || "—") + ' <span class="cell-null mono">' + esc(w.material_code || "") + "</span></td>" +
          '<td class="num">' + esc(formatQty(w.planned_qty)) + "</td>" +
          '<td class="num">' + esc(formatQty(w.completed_qty)) + "</td>" +
          '<td class="num">' + esc(formatQty(w.scrap_qty)) + "</td>" +
          "<td>" + esc(w.workshop_name || "—") + "</td>" +
          '<td class="num">' + esc(root.formatDate(w.plan_start_date)) + "</td>" +
          '<td><span class="tag ' + tag + '">' + esc(tEnum("wo", status)) + "</span></td>" +
          '<td class="actions-cell">' + actions + "</td>" +
          "</tr>"
        );
      })
      .join("");

    var statusOptions = [{ value: "", label: t("allStatus") }].concat(
      ["CREATED", "RELEASED", "IN_PROGRESS", "COMPLETED", "CLOSED", "CANCELLED"].map(function (value) {
        return { value: value, label: tEnum("wo", value) };
      })
    );
    container.innerHTML =
      pageHead(t("workOrderTitle"), t("workOrderDesc"), can("prd:wo:add") ? '<button type="button" class="btn btn--primary" id="btn-new-wo">' + esc(t("newWorkOrder")) + "</button>" : "") +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="wo-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(woState.keyword) + '">' +
      selectHtml("wo-status", statusOptions, woState.status) +
      '<button type="button" class="btn" id="wo-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="wo-reset-btn">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colWoNo")) + "</th><th>" + esc(t("colMaterialName")) + '</th><th class="num">' + esc(t("colPlannedQty")) + '</th><th class="num">' + esc(t("colCompletedQty")) + '</th><th class="num">' + esc(t("colScrapQty")) + "</th>" +
      "<th>" + esc(t("colWorkshop")) + '</th><th class="num">' + esc(t("colPlanStart")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      pagerHtml("wo", woState.page, pages, total) +
      "</section>";

    container.querySelector("#wo-status").addEventListener("change", function (event) {
      woState.status = event.target.value;
      woState.page = 1;
      reload();
    });
    bindSearch(container, "wo", woState, "wo-search", reload);
    bindPager(container, "wo", woState, pages, reload);
    var newWoBtn = container.querySelector("#btn-new-wo");
    if (newWoBtn) {
      newWoBtn.addEventListener("click", function () {
        openWoEditor(null, reload);
      });
    }

    var byId = {};
    items.forEach(function (w) { byId[String(w.wo_id)] = w; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var wo = byId[id];
        if (!wo) return;
        try {
          if (act === "detail") {
            await openWoDetail(wo.wo_id);
          } else if (act === "edit") {
            await openWoEditor(wo.wo_id, reload);
          } else if (act === "release") {
            if (!(await root.confirm(t("woReleaseMsg"), tEnum("wo", "RELEASED")))) return;
            await api("POST", "/api/v1/erp/prd/work-orders/" + wo.wo_id + "/release");
            root.toast(t("woReleased"), "success");
            await reload();
          } else if (act === "start") {
            if (!(await root.confirm(t("woStartMsg"), tEnum("wo", "IN_PROGRESS")))) return;
            await api("POST", "/api/v1/erp/prd/work-orders/" + wo.wo_id + "/start");
            root.toast(t("woStarted"), "success");
            await reload();
          } else if (act === "complete") {
            openWoCompleteModal(wo, reload);
          } else if (act === "close") {
            if (!(await root.confirm(t("woCloseMsg"), tEnum("wo", "CLOSED")))) return;
            await api("POST", "/api/v1/erp/prd/work-orders/" + wo.wo_id + "/close");
            root.toast(t("woClosed"), "success");
            await reload();
          } else if (act === "cancel") {
            if (!(await root.confirm(t("woCancelMsg"), tEnum("wo", "CANCELLED"), true))) return;
            await api("POST", "/api/v1/erp/prd/work-orders/" + wo.wo_id + "/cancel");
            root.toast(t("woCancelled"), "success");
            await reload();
          } else if (act === "delete") {
            if (!(await root.confirm(t("woDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/prd/work-orders/" + wo.wo_id);
            root.toast(t("woDeleted"), "success");
            await reload();
          }
        } catch (error) {
          root.toast(t("opFailed", { msg: error.message }), "error");
        }
      });
    });
  }

  async function openWoDetail(woId) {
    var body = await api("GET", "/api/v1/erp/prd/work-orders/" + woId);
    var w = body.data || {};
    var status = String(w.wo_status || "");
    var bomLines = Array.isArray(w.bom_lines) ? w.bom_lines : [];
    var html =
      '<div class="detail-grid">' +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colWoNo")) + '</span><span class="detail-value mono">' + esc(w.wo_no || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value"><span class="tag ' + (WO_TAG[status] || "tag--muted") + '">' + esc(tEnum("wo", status)) + "</span></span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("formMaterial")) + '</span><span class="detail-value">' + esc((w.material_code || "") + " · " + (w.material_name || "—")) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colPlannedQty")) + '</span><span class="detail-value">' + esc(formatQty(w.planned_qty) + " " + (w.unit_name || "")) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colCompletedQty")) + '</span><span class="detail-value">' + esc(formatQty(w.completed_qty) + " / " + t("colScrapQty") + " " + formatQty(w.scrap_qty)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colWorkshop")) + '</span><span class="detail-value">' + esc(w.workshop_name || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colPlanStart")) + '</span><span class="detail-value">' + esc(root.formatDate(w.plan_start_date)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colPlanEnd")) + '</span><span class="detail-value">' + esc(root.formatDate(w.plan_end_date)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colBom")) + '</span><span class="detail-value">' + esc(w.bom_name || "—") + (w.bom_version ? " (" + esc(w.bom_version) + ")" : "") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colRemark")) + '</span><span class="detail-value">' + esc(w.remark || "—") + "</span></div>" +
      "</div>" +
      '<div class="modal-subhead"><h4 class="panel-title">' + esc(t("colBomLines")) + "</h4></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colUnit")) + '</th><th class="num">' + esc(t("colPerParent")) + '</th><th class="num">' + esc(t("colLossRate")) + "</th>" +
      "</tr></thead><tbody>" +
      (bomLines.length
        ? lineRowsHtml(bomLines, [
            { render: function (l) { return esc(l.material_code || "—"); } },
            { render: function (l) { return esc(l.material_name || "—"); } },
            { render: function (l) { return esc(l.unit || "—"); } },
            { num: true, render: function (l) { return esc(formatQty(l.quantity_per_parent)); } },
            { num: true, render: function (l) { return esc(l.loss_rate === null || l.loss_rate === undefined ? "—" : Number(l.loss_rate) + "%"); } },
          ])
        : '<tr><td colspan="5" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>";
    root.openModal({ title: t("workOrderTitle") + " · " + (w.wo_no || ""), size: "lg", body: html, footer: [{ label: t("close"), onClick: function (h) { h.close(); } }] });
  }

  async function openWoEditor(woId, onDone) {
    var options = await fetchOptions(true);
    var isEdit = !!woId;
    var wo = null;
    if (isEdit) {
      var res = await api("GET", "/api/v1/erp/prd/work-orders/" + woId);
      wo = res.data || {};
    }
    var materials = options.materials || [];
    var boms = options.boms || [];
    var workshops = (options.workshops || []).map(function (x) { return x.workshop_name; }).filter(Boolean);
    var bomOptions = [{ value: "", label: t("bomAuto") }].concat(
      boms.map(function (b) {
        return { value: b.bom_id, label: (b.bom_name || b.bom_id) + (b.material_name ? " · " + b.material_name : "") };
      })
    );
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formMaterial"), selectHtml("wo-material", entityOptions(materials, "material_id", function (m) { return (m.material_code ? m.material_code + " · " : "") + (m.material_name || m.material_id); }, t("selectMaterial")), wo ? wo.material_id : ""), { required: true }) +
      fieldHtml(t("formPlannedQty"), '<input class="input input--num" id="wo-qty" inputmode="decimal" value="' + esc(wo ? formatQty(wo.planned_qty) : "1") + '">', { required: true }) +
      fieldHtml(t("formPlanStart"), '<input class="input" type="date" id="wo-start" value="' + esc(wo && wo.plan_start_date ? String(wo.plan_start_date).slice(0, 10) : todayStr()) + '">') +
      fieldHtml(t("formPlanEnd"), '<input class="input" type="date" id="wo-end" value="' + esc(wo && wo.plan_end_date ? String(wo.plan_end_date).slice(0, 10) : "") + '">') +
      fieldHtml(t("formWorkshop"), '<input class="input" id="wo-workshop" list="wo-workshop-list" value="' + esc(wo ? wo.workshop_name || "" : "") + '"><datalist id="wo-workshop-list">' + workshops.map(function (w) { return '<option value="' + esc(w) + '"></option>'; }).join("") + "</datalist>") +
      fieldHtml(t("formBom"), selectHtml("wo-bom", bomOptions, wo && wo.bom_id ? wo.bom_id : ""), { hint: t("bomAuto") }) +
      fieldHtml(t("formRemark"), '<input class="input" id="wo-remark" value="' + esc(wo ? wo.remark || "" : "") + '">', { full: true }) +
      "</div>" +
      '<p class="modal-error" id="wo-error"></p>';

    root.openModal({
      title: isEdit ? t("editWorkOrder") : t("newWorkOrder"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "wo-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#wo-error");
            errEl.textContent = "";
            var materialId = h.body.querySelector("#wo-material").value;
            var qty = h.body.querySelector("#wo-qty").value.trim();
            if (!materialId) { errEl.textContent = t("requiredField", { field: t("formMaterial") }); return; }
            if (!isNumber(qty) || Number(qty) <= 0) { errEl.textContent = t("requiredField", { field: t("formPlannedQty") }); return; }
            var payload = {
              materialId: materialId,
              plannedQty: qty,
              planStartDate: h.body.querySelector("#wo-start").value,
              planEndDate: h.body.querySelector("#wo-end").value,
              workshopName: h.body.querySelector("#wo-workshop").value.trim(),
              remark: h.body.querySelector("#wo-remark").value.trim(),
            };
            var bomId = h.body.querySelector("#wo-bom").value;
            if (bomId) payload.bomId = bomId;
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/prd/work-orders/" + woId, payload);
              else await api("POST", "/api/v1/erp/prd/work-orders", payload);
              root.toast(t("woSaved"), "success");
              h.close();
              await onDone();
            } catch (error) {
              errEl.textContent = error.message;
            } finally {
              btn.disabled = false;
            }
          },
        },
      ],
    });
  }

  function openWoCompleteModal(wo, onDone) {
    var planned = Number(wo.planned_qty) || 0;
    var html =
      '<div class="form-grid">' +
      fieldHtml(t("completedQtyLabel"), '<input class="input input--num" id="wc-completed" inputmode="decimal" value="' + esc(formatQty(planned)) + '">', { required: true }) +
      fieldHtml(t("scrapQtyLabel"), '<input class="input input--num" id="wc-scrap" inputmode="decimal" value="0">') +
      "</div>" +
      '<p class="field-hint">' + esc(t("colPlannedQty") + ": " + formatQty(planned)) + "</p>" +
      '<p class="modal-error" id="wc-error"></p>';
    root.openModal({
      title: t("completeWoTitle") + " · " + (wo.wo_no || ""),
      body: html,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("completeConfirm"),
          kind: "primary",
          id: "wc-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#wc-error");
            errEl.textContent = "";
            var completed = h.body.querySelector("#wc-completed").value.trim();
            var scrap = h.body.querySelector("#wc-scrap").value.trim() || "0";
            if (!isNumber(completed) || Number(completed) < 0 || !isNumber(scrap) || Number(scrap) < 0) {
              errEl.textContent = t("requiredField", { field: t("completedQtyLabel") });
              return;
            }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/prd/work-orders/" + wo.wo_id + "/complete", { completedQty: completed, scrapQty: scrap });
              root.toast(t("woCompleted"), "success");
              h.close();
              await onDone();
            } catch (error) {
              errEl.textContent = error.message;
            } finally {
              btn.disabled = false;
            }
          },
        },
      ],
    });
  }

  // ==================== 采购申请 ====================
  var reqState = { page: 1, keyword: "", status: "" };
  var REQ_TAG = { DRAFT: "tag--muted", SUBMITTED: "tag--warn", APPROVED: "tag--info", REJECTED: "tag--danger", CONVERTED: "tag--ok", CANCELLED: "tag--muted" };

  async function renderRequisitions(container) {
    var query = "?page=" + reqState.page + "&pageSize=10&keyword=" + encodeURIComponent(reqState.keyword) + "&status=" + encodeURIComponent(reqState.status);
    var body = await api("GET", "/api/v1/erp/pu/requisitions" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && reqState.page > 1) { reqState.page = 1; return renderRequisitions(container); }
    var reload = function () { return renderRequisitions(container); };

    var rows = items.map(function (r) {
      var status = String(r.status || "");
      var tag = REQ_TAG[status] || "tag--muted";
      var base = ' data-id="' + esc(r.requisition_id) + '">';
      var actions = '<button type="button" class="btn-link" data-act="detail"' + base + esc(t("detail")) + "</button>";
      if (status === "DRAFT") {
        if (can("pu:requisition:edit")) actions += '<button type="button" class="btn-link" data-act="edit"' + base + esc(t("edit")) + "</button>";
        if (can("pu:requisition:submit")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="submit"' + base + esc(t("reqSubmit")) + "</button>";
        if (can("pu:requisition:cancel")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="cancel"' + base + esc(tEnum("req", "CANCELLED")) + "</button>";
        if (can("pu:requisition:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete"' + base + esc(t("delete")) + "</button>";
      } else if (status === "SUBMITTED") {
        if (can("pu:requisition:approve")) {
          actions += '<button type="button" class="btn-link btn-link--ok" data-act="approve"' + base + esc(t("reqApprove")) + "</button>";
          actions += '<button type="button" class="btn-link btn-link--danger" data-act="reject"' + base + esc(t("reqReject")) + "</button>";
        }
        if (can("pu:requisition:cancel")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="cancel"' + base + esc(tEnum("req", "CANCELLED")) + "</button>";
      } else if (status === "APPROVED") {
        if (can("pu:requisition:convert")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="convert"' + base + esc(t("reqConvert")) + "</button>";
        if (can("pu:requisition:cancel")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="cancel"' + base + esc(tEnum("req", "CANCELLED")) + "</button>";
      }
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.requisition_no) + "</td>" +
        "<td>" + esc(r.requisition_name || "—") + "</td>" +
        "<td>" + esc(r.applicant_name || "—") + "</td>" +
        '<td class="num">' + esc(root.formatDate(r.requisition_date)) + "</td>" +
        '<td class="num">' + esc(r.line_count === null || r.line_count === undefined ? 0 : r.line_count) + "</td>" +
        '<td><span class="tag ' + tag + '">' + esc(tEnum("req", status)) + "</span>" +
        (r.converted_order_no ? ' <span class="mono cell-null">' + esc(r.converted_order_no) + "</span>" : "") + "</td>" +
        '<td class="actions-cell">' + actions + "</td>" +
        "</tr>"
      );
    }).join("");

    var statusOptions = [{ value: "", label: t("allStatus") }].concat(
      ["DRAFT", "SUBMITTED", "APPROVED", "REJECTED", "CONVERTED", "CANCELLED"].map(function (v) { return { value: v, label: tEnum("req", v) }; })
    );
    container.innerHTML =
      pageHead(t("requisitionTitle"), t("requisitionDesc"), can("pu:requisition:add") ? '<button type="button" class="btn btn--primary" id="btn-new-req">' + esc(t("newRequisition")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="req-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(reqState.keyword) + '">' +
      selectHtml("req-status", statusOptions, reqState.status) +
      '<button type="button" class="btn" id="req-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="req-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colReqNo")) + "</th><th>" + esc(t("colReqName")) + "</th><th>" + esc(t("colApplicant")) + '</th><th class="num">' + esc(t("colReqDate")) + '</th><th class="num">' + esc(t("colLines")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th>" +
      "</tr></thead><tbody>" + (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" + pagerHtml("req", reqState.page, pages, total) + "</section>";

    container.querySelector("#req-status").addEventListener("change", function (event) { reqState.status = event.target.value; reqState.page = 1; reload(); });
    var searchInput = container.querySelector("#req-search");
    var doSearch = function () { reqState.keyword = searchInput.value.trim(); reqState.page = 1; reload(); };
    container.querySelector("#req-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) { if (event.key === "Enter") doSearch(); });
    container.querySelector("#req-reset-btn").addEventListener("click", function () { reqState.keyword = ""; reqState.status = ""; reqState.page = 1; reload(); });
    container.querySelector("#req-prev").addEventListener("click", function () { if (reqState.page > 1) { reqState.page -= 1; reload(); } });
    container.querySelector("#req-next").addEventListener("click", function () { if (reqState.page < pages) { reqState.page += 1; reload(); } });
    var newBtn = container.querySelector("#btn-new-req");
    if (newBtn) newBtn.addEventListener("click", function () { openReqEditor(null, reload); });

    var byId = {};
    items.forEach(function (r) { byId[String(r.requisition_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var r = byId[button.getAttribute("data-id")];
        var act = button.getAttribute("data-act");
        if (!r) return;
        try {
          if (act === "detail") await openReqDetail(r.requisition_id);
          else if (act === "edit") await openReqEditor(r.requisition_id, reload);
          else if (act === "submit") {
            if (!(await root.confirm(t("reqSubmitMsg"), t("reqSubmit")))) return;
            await api("POST", "/api/v1/erp/pu/requisitions/" + r.requisition_id + "/submit");
            root.toast(t("reqSubmitted"), "success");
            await reload();
          } else if (act === "approve") await openReqApproveModal(r.requisition_id, reload);
          else if (act === "reject") {
            if (!(await root.confirm(t("reqRejectMsg"), t("reqReject"), true))) return;
            await api("POST", "/api/v1/erp/pu/requisitions/" + r.requisition_id + "/reject");
            root.toast(t("reqRejected"), "success");
            await reload();
          } else if (act === "cancel") {
            if (!(await root.confirm(t("reqCancelMsg"), tEnum("req", "CANCELLED"), true))) return;
            await api("POST", "/api/v1/erp/pu/requisitions/" + r.requisition_id + "/cancel");
            root.toast(t("reqCancelled"), "success");
            await reload();
          } else if (act === "delete") {
            if (!(await root.confirm(t("reqDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/pu/requisitions/" + r.requisition_id);
            root.toast(t("reqDeleted"), "success");
            await reload();
          } else if (act === "convert") await openReqConvertModal(r, reload);
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openReqDetail(reqId) {
    var res = await api("GET", "/api/v1/erp/pu/requisitions/" + reqId);
    var r = res.data || {};
    var status = String(r.status || "");
    var lines = Array.isArray(r.lines) ? r.lines : [];
    var html =
      '<div class="detail-grid">' +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colReqNo")) + '</span><span class="detail-value mono">' + esc(r.requisition_no || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value"><span class="tag ' + (REQ_TAG[status] || "tag--muted") + '">' + esc(tEnum("req", status)) + "</span></span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colReqName")) + '</span><span class="detail-value">' + esc(r.requisition_name || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colApplicant")) + '</span><span class="detail-value">' + esc(r.applicant_name || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colReqDate")) + '</span><span class="detail-value">' + esc(root.formatDate(r.requisition_date)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colRequiredDate")) + '</span><span class="detail-value">' + esc(r.required_date ? root.formatDate(r.required_date) : "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colConvertedOrder")) + '</span><span class="detail-value mono">' + esc(r.converted_order_no || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colRemark")) + '</span><span class="detail-value">' + esc(r.remark || "—") + "</span></div>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colSpec")) + "</th><th>" + esc(t("colUnit")) + "</th>" +
      '<th class="num">' + esc(t("colApplyQty")) + '</th><th class="num">' + esc(t("colApprovedQty")) + '</th><th class="num">' + esc(t("colRequiredDate")) + "</th><th>" + esc(t("colRemark")) + "</th>" +
      "</tr></thead><tbody>" +
      (lines.length ? lineRowsHtml(lines, [
        { render: function (l) { return esc(l.material_code || "—"); } },
        { render: function (l) { return esc(l.material_name || "—"); } },
        { render: function (l) { return esc(l.material_spec || "—"); } },
        { render: function (l) { return esc(l.unit || "—"); } },
        { num: true, render: function (l) { return esc(formatQty(l.apply_quantity)); } },
        { num: true, render: function (l) { return esc(formatQty(l.approved_quantity)); } },
        { num: true, render: function (l) { return esc(l.required_date ? root.formatDate(String(l.required_date).slice(0, 10)) : "—"); } },
        { render: function (l) { return esc(l.remark || "—"); } },
      ]) : '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>";
    root.openModal({ title: t("requisitionTitle") + " · " + (r.requisition_no || ""), size: "lg", body: html, footer: [{ label: t("close"), onClick: function (h) { h.close(); } }] });
  }

  async function openReqEditor(reqId, onDone) {
    var options = await fetchOptions(true);
    var isEdit = !!reqId;
    var req = null;
    if (isEdit) req = (await api("GET", "/api/v1/erp/pu/requisitions/" + reqId)).data || {};
    var materials = options.materials || [];
    var lines = [];
    if (req && Array.isArray(req.lines)) {
      lines = req.lines.map(function (l) {
        return { materialId: String(l.material_id || ""), quantity: formatQty(l.apply_quantity), requiredDate: l.required_date ? String(l.required_date).slice(0, 10) : "", remark: l.remark || "" };
      });
    }
    if (!lines.length) lines = [{ materialId: "", quantity: "1", requiredDate: "", remark: "" }];
    var userNick = root.state && root.state.user ? root.state.user.nickName || root.state.user.userName || "" : "";
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formReqName"), '<input class="input" id="rq-name" value="' + esc(req ? req.requisition_name || "" : "") + '" placeholder="' + esc(t("formReqName")) + '">', { full: true }) +
      fieldHtml(t("formApplicant"), '<input class="input" id="rq-applicant" value="' + esc(req ? req.applicant_name || "" : userNick) + '">') +
      fieldHtml(t("formReqDate"), '<input class="input" type="date" id="rq-date" value="' + esc(req && req.requisition_date ? String(req.requisition_date).slice(0, 10) : todayStr()) + '">') +
      fieldHtml(t("formRequiredDate"), '<input class="input" type="date" id="rq-required" value="' + esc(req && req.required_date ? String(req.required_date).slice(0, 10) : "") + '">') +
      fieldHtml(t("formRemark"), '<input class="input" id="rq-remark" value="' + esc(req ? req.remark || "" : "") + '">') +
      "</div>" +
      '<div class="modal-subhead"><h4 class="panel-title">' + esc(t("reqLines")) + '</h4><button type="button" class="btn btn--sm" id="rq-add-line">' + esc(t("addRow")) + "</button></div>" +
      '<div class="table-wrap"><table class="lines-table"><thead><tr>' +
      '<th class="num">#</th><th>' + esc(t("formMaterial")) + '</th><th class="num">' + esc(t("colQuantity")) + '</th><th>' + esc(t("colRequiredDate")) + "</th><th>" + esc(t("colRemark")) + "</th><th></th>" +
      '</tr></thead><tbody id="rq-lines-body"></tbody></table></div>' +
      '<p class="modal-error" id="rq-error"></p>';

    function renderLines() {
      var tbody = modal.body.querySelector("#rq-lines-body");
      tbody.innerHTML = lines.map(function (line, index) {
        return (
          '<tr data-line="' + index + '">' +
          '<td class="num">' + (index + 1) + "</td>" +
          '<td class="col-account"><select class="select rq-line-material">' + materialOptionsHtml(materials, line.materialId) + "</select></td>" +
          '<td class="col-amount"><input class="input input--num rq-line-qty" inputmode="decimal" value="' + esc(line.quantity) + '"></td>' +
          '<td><input class="input rq-line-date" type="date" value="' + esc(line.requiredDate || "") + '"></td>' +
          '<td><input class="input rq-line-remark" value="' + esc(line.remark || "") + '"></td>' +
          '<td><button type="button" class="btn-link btn-link--danger rq-line-remove" aria-label="' + esc(t("delete")) + '">×</button></td>' +
          "</tr>"
        );
      }).join("");
      Array.prototype.forEach.call(tbody.querySelectorAll("tr"), function (tr, i) {
        var sel = tr.querySelector(".rq-line-material");
        var qty = tr.querySelector(".rq-line-qty");
        var date = tr.querySelector(".rq-line-date");
        var rmk = tr.querySelector(".rq-line-remark");
        sel.addEventListener("change", function () { lines[i].materialId = sel.value; });
        qty.addEventListener("input", function () { lines[i].quantity = qty.value; });
        date.addEventListener("input", function () { lines[i].requiredDate = date.value; });
        rmk.addEventListener("input", function () { lines[i].remark = rmk.value; });
        tr.querySelector(".rq-line-remove").addEventListener("click", function () {
          if (lines.length <= 1) lines[0] = { materialId: "", quantity: "1", requiredDate: "", remark: "" };
          else lines.splice(i, 1);
          renderLines();
        });
      });
    }

    var modal = root.openModal({
      title: isEdit ? t("editRequisition") : t("newRequisition"),
      size: "xl",
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "rq-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#rq-error");
            errEl.textContent = "";
            var cleanLines = [];
            for (var i = 0; i < lines.length; i++) {
              var line = lines[i];
              if (!line.materialId && String(line.quantity).trim() === "1" && !line.remark) continue;
              if (!line.materialId || !isNumber(line.quantity) || Number(line.quantity) <= 0) { errEl.textContent = t("requiredField", { field: t("formMaterial") + " / " + t("colQuantity") }); return; }
              cleanLines.push({ materialId: String(line.materialId), quantity: String(line.quantity).trim(), requiredDate: line.requiredDate || "", remark: String(line.remark || "").trim() });
            }
            if (!cleanLines.length) { errEl.textContent = t("requiredField", { field: t("reqLines") }); return; }
            var payload = {
              requisitionName: h.body.querySelector("#rq-name").value.trim(),
              applicantName: h.body.querySelector("#rq-applicant").value.trim(),
              requisitionDate: h.body.querySelector("#rq-date").value,
              requiredDate: h.body.querySelector("#rq-required").value,
              remark: h.body.querySelector("#rq-remark").value.trim(),
              lines: cleanLines,
            };
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/pu/requisitions/" + reqId, payload);
              else await api("POST", "/api/v1/erp/pu/requisitions", payload);
              root.toast(t("reqSaved"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    modal.body.querySelector("#rq-add-line").addEventListener("click", function () {
      lines.push({ materialId: "", quantity: "1", requiredDate: "", remark: "" });
      renderLines();
    });
    renderLines();
  }

  async function openReqApproveModal(reqId, onDone) {
    var res = await api("GET", "/api/v1/erp/pu/requisitions/" + reqId);
    var r = res.data || {};
    var lines = Array.isArray(r.lines) ? r.lines : [];
    var rowsHtml = lines.map(function (l) {
      return (
        '<tr data-line-id="' + esc(l.line_id) + '" data-apply="' + esc(formatQty(l.apply_quantity)) + '">' +
        '<td class="mono">' + esc(l.material_code || "—") + "</td>" +
        "<td>" + esc(l.material_name || "—") + "</td>" +
        '<td class="num">' + esc(formatQty(l.apply_quantity)) + "</td>" +
        '<td class="col-amount"><input class="input input--num rq-approve-qty" inputmode="decimal" value="' + esc(formatQty(l.apply_quantity)) + '"></td>' +
        "</tr>"
      );
    }).join("");
    var bodyHtml =
      '<p class="field-hint">' + esc(t("reqApproveHint")) + "</p>" +
      '<div class="table-wrap"><table class="lines-table"><thead><tr>' +
      "<th>" + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + '</th><th class="num">' + esc(t("colApplyQty")) + '</th><th class="num">' + esc(t("colApprovedQty")) + "</th>" +
      "</tr></thead><tbody>" + rowsHtml + "</tbody></table></div>" +
      '<p class="modal-error" id="rq-approve-error"></p>';
    root.openModal({
      title: t("reqApproveTitle") + " · " + (r.requisition_no || ""),
      size: "lg",
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("reqApprove"),
          kind: "primary",
          id: "rq-approve-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#rq-approve-error");
            errEl.textContent = "";
            var payloadLines = [];
            var invalid = false;
            Array.prototype.forEach.call(h.body.querySelectorAll("tbody tr"), function (tr) {
              var raw = tr.querySelector(".rq-approve-qty").value.trim();
              var apply = Number(tr.getAttribute("data-apply"));
              var val = raw === "" ? 0 : Number(raw);
              if (!isFinite(val) || val < 0 || val > apply) invalid = true;
              payloadLines.push({ lineId: tr.getAttribute("data-line-id"), approvedQuantity: raw === "" ? "0" : raw });
            });
            if (invalid) { errEl.textContent = t("reqApproveInvalid"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/pu/requisitions/" + reqId + "/approve", { lines: payloadLines });
              root.toast(t("reqApproved"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  async function openReqConvertModal(req, onDone) {
    var options = await fetchOptions(true);
    var vendors = options.vendors || [];
    var required = req.required_date ? String(req.required_date).slice(0, 10) : "";
    var bodyHtml =
      '<p class="field-hint">' + esc(t("reqConvertHint")) + "</p>" +
      '<div class="form-grid">' +
      fieldHtml(t("reqConvertVendor"), selectHtml("rqc-vendor", entityOptions(vendors, "vendor_id", function (v) { return (v.vendor_code ? v.vendor_code + " · " : "") + (v.vendor_name || v.vendor_id); }, t("selectVendor")), ""), { required: true }) +
      fieldHtml(t("reqConvertDate"), '<input class="input" type="date" id="rqc-date" value="' + esc(todayStr()) + '">', { required: true }) +
      fieldHtml(t("reqConvertExpected"), '<input class="input" type="date" id="rqc-expected" value="' + esc(required) + '">') +
      fieldHtml(t("reqConvertRemark"), '<input class="input" id="rqc-remark" placeholder="' + esc(t("reqConvertRemark")) + '">', { full: true }) +
      "</div>" +
      '<p class="modal-error" id="rqc-error"></p>';
    root.openModal({
      title: t("reqConvertTitle") + " · " + (req.requisition_no || ""),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("reqConvertConfirm"),
          kind: "primary",
          id: "rqc-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#rqc-error");
            errEl.textContent = "";
            var vendorId = h.body.querySelector("#rqc-vendor").value;
            if (!vendorId) { errEl.textContent = t("requiredField", { field: t("reqConvertVendor") }); return; }
            btn.disabled = true;
            try {
              var result = await api("POST", "/api/v1/erp/pu/requisitions/" + req.requisition_id + "/convert", {
                vendorId: vendorId,
                orderDate: h.body.querySelector("#rqc-date").value,
                expectedArrivalDate: h.body.querySelector("#rqc-expected").value,
                remark: h.body.querySelector("#rqc-remark").value.trim(),
              });
              var orderNo = result && result.data && result.data.order ? result.data.order.order_no : "";
              root.toast(t("reqConverted", { no: orderNo }), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  root.registerPage("erp/requisition/index", renderRequisitions);
  root.registerPage("erp/purchase/index", renderPurchase);
  root.registerPage("erp/sales-issue/index", renderSalesIssue);
  root.registerPage("erp/stock/index", renderStock);
  root.registerPage("erp/stock-tx/index", renderStockTx);
  root.registerPage("erp/work-order/index", renderWorkOrders);
})();
