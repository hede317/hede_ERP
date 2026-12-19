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

  // ==================== 通用单据页引擎（配置驱动：列表/新增/编辑/详情/状态动作） ====================
  var docStates = {};

  function camelCol(col) {
    return String(col).replace(/_([a-z0-9])/g, function (_, ch) { return ch.toUpperCase(); });
  }

  function docOptions(options, kind) {
    if (kind === "vendor") {
      return [{ value: "", label: t("selectVendor") }].concat((options.vendors || []).map(function (v) {
        return { value: String(v.vendor_id), label: (v.vendor_code ? v.vendor_code + " · " : "") + (v.vendor_name || "") };
      }));
    }
    if (kind === "warehouse") {
      return [{ value: "", label: t("selectWarehouse") }].concat((options.warehouses || []).map(function (w) {
        return { value: String(w.warehouse_id), label: (w.warehouse_code ? w.warehouse_code + " · " : "") + (w.warehouse_name || "") };
      }));
    }
    if (kind === "material") {
      return [{ value: "", label: t("selectMaterial") }].concat((options.materials || []).map(function (m) {
        return { value: String(m.material_id), label: (m.material_code || "") + " · " + (m.material_name || "") };
      }));
    }
    if (kind === "client") {
      return [{ value: "", label: t("selectClient") }].concat((options.clients || []).map(function (c) {
        return { value: String(c.client_id), label: (c.client_code ? c.client_code + " · " : "") + (c.client_name || "") };
      }));
    }
    return [{ value: "", label: "—" }];
  }

  function docLabel(spec, field) {
    var key = field.label || (spec.labels && spec.labels[field.col]);
    return key ? t(key) : field.col;
  }

  function docFmt(value, kind) {
    if (value === null || value === undefined || value === "") return "—";
    if (kind === "money") return root.formatMoney(value);
    if (kind === "qty" || kind === "number" || kind === "rate") return formatQty(value);
    if (kind === "date") return root.formatDate(value);
    if (kind === "flag") return Number(value) === 1 ? t("defaultYes") : t("defaultNo");
    return String(value);
  }

  function docLineEmpty(spec) {
    var line = {};
    (spec.lines.fields || []).forEach(function (f) { line[f.col] = f.def !== undefined ? f.def : ""; });
    return line;
  }

  function renderDocLineRows(tbody, spec, lines, materials) {
    var lspec = spec.lines;
    tbody.innerHTML = lines
      .map(function (line, index) {
        var cells = '<td class="num">' + (index + 1) + "</td>";
        lspec.fields.forEach(function (f) {
          var val = line[f.col] === null || line[f.col] === undefined ? "" : String(line[f.col]);
          if (f.kind === "material") {
            cells += '<td class="col-account"><select class="select doc-line-field" data-index="' + index + '" data-col="' + f.col + '">' + materialOptionsHtml(materials, val) + "</select></td>";
          } else if (f.kind === "date") {
            cells += '<td><input class="input doc-line-field" data-index="' + index + '" data-col="' + f.col + '" type="date" value="' + esc(val.slice(0, 10)) + '"></td>';
          } else if (f.kind === "qty" || f.kind === "money" || f.kind === "rate") {
            cells += '<td class="col-amount"><input class="input input--num doc-line-field" data-index="' + index + '" data-col="' + f.col + '" inputmode="decimal" value="' + esc(val) + '"></td>';
          } else {
            cells += '<td><input class="input doc-line-field" data-index="' + index + '" data-col="' + f.col + '" value="' + esc(val) + '"></td>';
          }
        });
        cells += '<td><button type="button" class="btn-link btn-link--danger doc-line-remove" data-index="' + index + '" aria-label="' + esc(t("delete")) + '">×</button></td>';
        return "<tr>" + cells + "</tr>";
      })
      .join("");
  }

  function docHeaderControl(spec, field, row, options) {
    var col = field.col;
    var raw = row ? row[col] : undefined;
    var value = raw === null || raw === undefined ? (field.def !== undefined ? field.def : "") : String(raw);
    if (field.kind === "vendor" || field.kind === "warehouse" || field.kind === "material" || field.kind === "client") {
      var opts = docOptions(options, field.kind);
      return (
        '<select class="select doc-field" data-col="' + col + '">' +
        opts.map(function (o) { return '<option value="' + esc(o.value) + '"' + (String(o.value) === String(value) ? " selected" : "") + ">" + esc(o.label) + "</option>"; }).join("") +
        "</select>"
      );
    }
    if (field.kind === "date") {
      return '<input class="input doc-field" data-col="' + col + '" type="date" value="' + esc(value.slice(0, 10)) + '">';
    }
    if (field.kind === "number" || field.kind === "qty" || field.kind === "money" || field.kind === "rate") {
      return '<input class="input input--num doc-field" data-col="' + col + '" inputmode="decimal" value="' + esc(formatQty(value)) + '">';
    }
    return '<input class="input doc-field" data-col="' + col + '" value="' + esc(value) + '">';
  }

  async function openDocEditor(spec, row, onDone) {
    var options = await fetchOptions(true);
    var isEdit = !!row;
    var detail = null;
    if (isEdit) detail = (await api("GET", spec.api + "/" + row[spec.pk])).data || {};
    var materials = options.materials || [];
    var lines = [];
    if (spec.lines) {
      if (isEdit && Array.isArray(detail.lines)) {
        lines = detail.lines.map(function (l) {
          var line = {};
          spec.lines.fields.forEach(function (f) {
            var value = l[f.col];
            line[f.col] = value === null || value === undefined ? "" : String(value).trim();
          });
          return line;
        });
      }
      if (!lines.length) lines = [docLineEmpty(spec)];
    }
    var headerHtml = '<div class="form-grid">';
    spec.fields.forEach(function (f) {
      headerHtml += fieldHtml(docLabel(spec, f), docHeaderControl(spec, f, detail, options), { required: !!f.required, full: !!f.full });
    });
    headerHtml += "</div>";
    var linesHtml = "";
    if (spec.lines) {
      linesHtml =
        '<div class="modal-subhead"><h4 class="panel-title">' + esc(t(spec.lines.labelKey)) + '</h4><button type="button" class="btn btn--sm" id="doc-add-line">' + esc(t("addRow")) + "</button></div>" +
        '<div class="table-wrap"><table class="lines-table"><thead><tr><th class="num">#</th>' +
        spec.lines.fields.map(function (f) { return "<th>" + esc(f.label ? t(f.label) : (spec.labels && spec.labels[f.col] ? t(spec.labels[f.col]) : f.col)) + "</th>"; }).join("") +
        "<th></th></tr></thead><tbody id=\"doc-lines-body\"></tbody></table></div>";
    }
    var bodyHtml = headerHtml + linesHtml + '<p class="modal-error" id="doc-error"></p>';
    var modal = root.openModal({
      title: isEdit ? t(spec.editKey) : t(spec.newKey),
      size: "xl",
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "doc-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#doc-error");
            errEl.textContent = "";
            var payload = {};
            var missing = false;
            spec.fields.forEach(function (f) {
              var el = h.body.querySelector('.doc-field[data-col="' + f.col + '"]');
              var value = el ? String(el.value || "").trim() : "";
              if (f.required && !value) missing = true;
              payload[camelCol(f.col)] = value;
            });
            if (missing) { errEl.textContent = t("billRequired"); return; }
            if (spec.lines) {
              var clean = [];
              var badLine = false;
              for (var i = 0; i < lines.length; i++) {
                var line = lines[i];
                var empty = true;
                spec.lines.fields.forEach(function (f) { if (String(line[f.col] || "").trim() !== "") empty = false; });
                if (empty) continue;
                spec.lines.fields.forEach(function (f) {
                  var val = String(line[f.col] || "").trim();
                  if (f.required && !val) badLine = true;
                  if ((f.kind === "qty" || f.kind === "money" || f.kind === "rate") && val !== "" && (!isNumber(val) || Number(val) < 0)) badLine = true;
                  if (f.kind === "qty" && f.required && isNumber(val) && Number(val) <= 0) badLine = true;
                });
                var obj = {};
                spec.lines.fields.forEach(function (f) { obj[camelCol(f.col)] = String(line[f.col] || "").trim(); });
                clean.push(obj);
              }
              if (badLine) { errEl.textContent = t("billLineInvalid"); return; }
              if (!clean.length) { errEl.textContent = t("billLinesRequired"); return; }
              payload.lines = clean;
            }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", spec.api + "/" + row[spec.pk], payload);
              else await api("POST", spec.api, payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    if (spec.lines) {
      var tbody = modal.body.querySelector("#doc-lines-body");
      var sync = function () { renderDocLineRows(tbody, spec, lines, materials); };
      var update = function (event) {
        var el = event.target;
        if (!el.classList || !el.classList.contains("doc-line-field")) return;
        var index = Number(el.getAttribute("data-index"));
        lines[index][el.getAttribute("data-col")] = el.value;
      };
      tbody.addEventListener("change", update);
      tbody.addEventListener("input", update);
      tbody.addEventListener("click", function (event) {
        if (!event.target.classList || !event.target.classList.contains("doc-line-remove")) return;
        var index = Number(event.target.getAttribute("data-index"));
        if (lines.length <= 1) lines[0] = docLineEmpty(spec);
        else lines.splice(index, 1);
        sync();
      });
      modal.body.querySelector("#doc-add-line").addEventListener("click", function () {
        lines.push(docLineEmpty(spec));
        sync();
      });
      sync();
    }
  }

  async function openDocDetail(spec, id) {
    var row = (await api("GET", spec.api + "/" + id)).data || {};
    var html = '<div class="detail-grid">';
    if (spec.statuses) {
      var detailStatus = row[spec.statusCol || "status"];
      html +=
        '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value"><span class="tag ' + (spec.tag[detailStatus] || "tag--muted") + '">' + esc(tEnum(spec.statusPrefix, detailStatus)) + "</span></span></div>";
    }
    spec.fields.forEach(function (f) {
      var showCol = f.show || (f.kind === "vendor" ? "vendor_name" : f.kind === "client" ? "client_name" : f.kind === "warehouse" ? "warehouse_name" : f.kind === "material" ? "material_name" : f.col);
      var value = row[showCol];
      var text = value === null || value === undefined || value === "" ? "—" : docFmt(value, f.kind === "number" ? "qty" : f.kind);
      if (f.kind === "vendor" || f.kind === "material" || f.kind === "client") text = value || "—";
      html += '<div class="detail-item"><span class="detail-label">' + esc(docLabel(spec, f)) + '</span><span class="detail-value">' + esc(text) + "</span></div>";
    });
    html += "</div>";
    if (spec.lines) {
      var lcols = spec.lines.cols;
      var rows = Array.isArray(row.lines) ? row.lines : [];
      html +=
        '<div class="table-wrap"><table><thead><tr>' +
        lcols.map(function (c) { return '<th class="' + (c.kind === "money" || c.kind === "qty" || c.kind === "number" || c.kind === "rate" ? "num" : "") + '">' + esc(t(c.label)) + "</th>"; }).join("") +
        "</tr></thead><tbody>" +
        (rows.length
          ? rows.map(function (l) {
              return "<tr>" + lcols.map(function (c) { return '<td class="' + (c.kind === "money" || c.kind === "qty" || c.kind === "number" || c.kind === "rate" ? "num" : "") + '">' + esc(docFmt(l[c.col], c.kind)) + "</td>"; }).join("") + "</tr>";
            }).join("")
          : '<tr><td colspan="' + lcols.length + '" class="empty">' + esc(t("noData")) + "</td></tr>") +
        "</tbody></table></div>";
    }
    root.openModal({ title: t(spec.titleKey) + " · " + (row[spec.noCol || spec.pk] || ""), size: "xl", body: html, footer: [{ label: t("close"), onClick: function (h) { h.close(); } }] });
  }

  async function renderDocPage(container, spec) {
    var state = docStates[spec.route] || (docStates[spec.route] = { page: 1, keyword: "", status: "" });
    var query = "?page=" + state.page + "&pageSize=10&keyword=" + encodeURIComponent(state.keyword);
    if (spec.filterable) query += "&status=" + encodeURIComponent(state.status);
    var body = await api("GET", spec.api + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && state.page > 1) { state.page = 1; return renderDocPage(container, spec); }
    var reload = function () { return renderDocPage(container, spec); };

    var columns = spec.columns || [];
    var headCols = columns.map(function (c) { return '<th class="' + (c.kind === "money" || c.kind === "qty" || c.kind === "number" || c.kind === "rate" ? "num" : "") + '">' + esc(t(c.label)) + "</th>"; }).join("");
    if (spec.statuses) headCols += "<th>" + esc(t("colStatus")) + "</th>";
    headCols += "<th>" + esc(t("actions")) + "</th>";

    var rows = items.map(function (r) {
      var status = String(r[spec.statusCol || "status"] || "");
      var editable = !spec.statuses || !spec.editable || spec.editable.indexOf(status) >= 0;
      var base = ' data-id="' + esc(r[spec.pk]) + '">';
      var actions = '<button type="button" class="btn-link" data-act="detail"' + base + esc(t("detail")) + "</button>";
      if (editable) {
        if (can(spec.perm + ":edit")) actions += '<button type="button" class="btn-link" data-act="edit"' + base + esc(t("edit")) + "</button>";
        if (can(spec.perm + ":delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete"' + base + esc(t("delete")) + "</button>";
      }
      (spec.actions || []).forEach(function (a) {
        if (spec.statuses && a.from && a.from.indexOf(status) < 0) return;
        if (a.when && !a.when(r)) return;
        if (!can(spec.perm + ":" + a.name)) return;
        actions += '<button type="button" class="btn-link' + (a.kind ? " btn-link--" + a.kind : "") + '" data-act="action" data-action="' + esc(a.name) + '"' + base + esc(t(a.label)) + "</button>";
      });
      (spec.rowActions || []).forEach(function (ra) {
        if (ra.when && !ra.when(r)) return;
        if (ra.perm && !can(ra.perm)) return;
        actions += '<button type="button" class="btn-link' + (ra.kind ? " btn-link--" + ra.kind : "") + '" data-act="row-action" data-row-action="' + esc(ra.name) + '"' + base + esc(t(ra.labelKey)) + "</button>";
      });
      var cells = columns.map(function (c) { return '<td class="' + (c.mono ? "mono" : c.kind === "money" || c.kind === "qty" || c.kind === "number" || c.kind === "rate" ? "num" : "") + '">' + esc(docFmt(r[c.col], c.kind)) + "</td>"; }).join("");
      if (spec.statuses) cells += '<td><span class="tag ' + (spec.tag[status] || "tag--muted") + '">' + esc(tEnum(spec.statusPrefix, status)) + "</span></td>";
      return "<tr>" + cells + '<td class="actions-cell">' + actions + "</td></tr>";
    }).join("");

    var filterHtml = "";
    if (spec.filterable) {
      filterHtml = selectHtml("doc-status-filter", [{ value: "", label: t("allStatus") }].concat(spec.statuses.map(function (v) { return { value: v, label: tEnum(spec.statusPrefix, v) }; })), state.status);
    }
    var headActions = "";
    if (can(spec.perm + ":add")) headActions += '<button type="button" class="btn btn--primary" id="doc-new-btn">' + esc(t(spec.newKey)) + "</button>";
    (spec.extraButtons || []).forEach(function (b) {
      if (b.perm && !can(b.perm)) return;
      headActions += '<button type="button" class="btn" id="' + esc(b.id) + '">' + esc(t(b.labelKey)) + "</button>";
    });
    container.innerHTML =
      pageHead(t(spec.titleKey), t(spec.descKey), headActions) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="doc-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(state.keyword) + '">' + filterHtml +
      '<button type="button" class="btn" id="doc-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="doc-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' + headCols + "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="' + (columns.length + 2) + '" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" + pagerHtml("doc", state.page, pages, total) + "</section>";

    var newBtn = container.querySelector("#doc-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openDocEditor(spec, null, reload); });
    (spec.extraButtons || []).forEach(function (b) {
      var extraBtn = container.querySelector("#" + b.id);
      if (extraBtn) extraBtn.addEventListener("click", function () { b.onClick(reload); });
    });
    if (spec.filterable) {
      container.querySelector("#doc-status-filter").addEventListener("change", function (event) { state.status = event.target.value; state.page = 1; reload(); });
    }
    var searchInput = container.querySelector("#doc-search");
    var doSearch = function () { state.keyword = searchInput.value.trim(); state.page = 1; reload(); };
    container.querySelector("#doc-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) { if (event.key === "Enter") doSearch(); });
    container.querySelector("#doc-reset-btn").addEventListener("click", function () { state.keyword = ""; state.status = ""; state.page = 1; reload(); });
    container.querySelector("#doc-prev").addEventListener("click", function () { if (state.page > 1) { state.page -= 1; reload(); } });
    container.querySelector("#doc-next").addEventListener("click", function () { if (state.page < pages) { state.page += 1; reload(); } });

    var byId = {};
    items.forEach(function (r) { byId[String(r[spec.pk])] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = byId[String(id)];
        try {
          if (act === "detail") { await openDocDetail(spec, id); return; }
          if (act === "edit") { await openDocEditor(spec, row, reload); return; }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", spec.api + "/" + id);
            root.toast(t("deletedOk"), "success");
            await reload();
            return;
          }
          if (act === "action") {
            var actionName = button.getAttribute("data-action");
            var actionSpec = (spec.actions || []).filter(function (a) { return a.name === actionName; })[0] || {};
            var actionLabel = t(actionSpec.label || actionName);
            if (!(await root.confirm(t("docActionConfirm", { action: actionLabel }), actionLabel, actionSpec.kind === "danger"))) return;
            await api("POST", spec.api + "/" + id + "/actions/" + actionName);
            root.toast(t("docActionDone"), "success");
            await reload();
          }
          if (act === "row-action") {
            var rowActionName = button.getAttribute("data-row-action");
            var rowAction = (spec.rowActions || []).filter(function (ra) { return ra.name === rowActionName; })[0];
            if (rowAction && rowAction.onClick) await rowAction.onClick(row, reload);
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  function registerDoc(spec) {
    root.registerPage(spec.route, function (container) { return renderDocPage(container, spec); });
  }

  // ---------- 单据规格：采购合同 / 采购发票 / 采购退货 / 供应商评价 ----------
  registerDoc({
    route: "erp/contract/index", api: "/api/v1/erp/pu/contracts", perm: "pu:contract", pk: "contract_id", noCol: "contract_no",
    titleKey: "contractTitle", descKey: "contractDesc", newKey: "newContract", editKey: "editContract",
    statusPrefix: "contract", statuses: ["DRAFT", "ACTIVE", "COMPLETED", "TERMINATED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", ACTIVE: "tag--info", COMPLETED: "tag--ok", TERMINATED: "tag--warn", CANCELLED: "tag--muted" },
    labels: { contract_no: "colContractNo", contract_name: "colContractName", vendor_id: "colVendor", contract_type: "colContractType", sign_date: "colSignDate", effective_date: "colEffectiveDate", expiry_date: "colExpiryDate", currency: "colCurrency", payment_terms: "colPaymentTerms", remark: "colRemark", total_amount: "colTotalAmount", line_count: "colLines", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", unit: "colUnit", quantity: "colQuantity", unit_price: "colUnitPrice", line_amount: "colLineAmount", delivery_date: "colDeliveryDate" },
    columns: [
      { col: "contract_no", mono: true, label: "colContractNo" },
      { col: "contract_name", label: "colContractName" },
      { col: "vendor_name", label: "colVendor" },
      { col: "total_amount", kind: "money", label: "colTotalAmount" },
      { col: "sign_date", kind: "date", label: "colSignDate" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "contract_name", kind: "text", required: true },
      { col: "vendor_id", kind: "vendor", required: true },
      { col: "contract_type", kind: "text" },
      { col: "sign_date", kind: "date", required: true, def: todayStr() },
      { col: "effective_date", kind: "date" },
      { col: "expiry_date", kind: "date" },
      { col: "currency", kind: "text", def: "CNY" },
      { col: "payment_terms", kind: "text" },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "contractLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "quantity", kind: "qty", required: true, def: "1" },
        { col: "unit_price", kind: "money", def: "0" },
        { col: "delivery_date", kind: "date" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "material_spec", label: "colSpec" },
        { col: "unit", label: "colUnit" },
        { col: "quantity", kind: "qty", label: "colQuantity" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "line_amount", kind: "money", label: "colLineAmount" },
        { col: "delivery_date", kind: "date", label: "colDeliveryDate" },
        { col: "remark", label: "colRemark" },
      ],
    },
    actions: [
      { name: "activate", from: ["DRAFT"], label: "docActivate", kind: "ok" },
      { name: "complete", from: ["ACTIVE"], label: "docComplete", kind: "ok" },
      { name: "terminate", from: ["ACTIVE"], label: "docTerminate", kind: "warn" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/invoice/index", api: "/api/v1/erp/pu/invoices", perm: "pu:invoice", pk: "invoice_id", noCol: "invoice_no",
    titleKey: "invoiceTitle", descKey: "invoiceDesc", newKey: "newInvoice", editKey: "editInvoice",
    statusPrefix: "invoice", statuses: ["DRAFT", "VERIFIED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", VERIFIED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { invoice_no: "colInvoiceNo", supplier_invoice_no: "colSupplierInvoiceNo", invoice_type: "colInvoiceType", vendor_id: "colVendor", invoice_date: "colInvoiceDate", tax_rate: "colTaxRate", tax_amount: "colTaxAmount", verified_amount: "colVerifiedAmount", line_count: "colLines", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", unit: "colUnit", quantity: "colQuantity", unit_price: "colUnitPrice", line_amount: "colLineAmount", total_amount: "colLineAmount" },
    columns: [
      { col: "invoice_no", mono: true, label: "colInvoiceNo" },
      { col: "supplier_invoice_no", mono: true, label: "colSupplierInvoiceNo" },
      { col: "vendor_name", label: "colVendor" },
      { col: "invoice_date", kind: "date", label: "colInvoiceDate" },
      { col: "amount", kind: "money", label: "colAmountExclTax" },
      { col: "tax_amount", kind: "money", label: "colTaxAmount" },
      { col: "total_amount", kind: "money", label: "colTotalAmount" },
    ],
    fields: [
      { col: "supplier_invoice_no", kind: "text", required: true },
      { col: "invoice_type", kind: "text", def: "VAT" },
      { col: "vendor_id", kind: "vendor", required: true },
      { col: "invoice_date", kind: "date", required: true, def: todayStr() },
      { col: "currency", kind: "text", def: "CNY" },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "invoiceLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "quantity", kind: "qty", required: true, def: "1" },
        { col: "unit_price", kind: "money", def: "0" },
        { col: "tax_rate", kind: "rate", def: "13" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "unit", label: "colUnit" },
        { col: "quantity", kind: "qty", label: "colQuantity" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "tax_rate", kind: "rate", label: "colTaxRate" },
        { col: "line_amount", kind: "money", label: "colAmountExclTax" },
        { col: "tax_amount", kind: "money", label: "colTaxAmount" },
        { col: "total_amount", kind: "money", label: "colLineAmount" },
      ],
    },
    actions: [
      { name: "verify", from: ["DRAFT"], label: "docVerify", kind: "ok" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/return/index", api: "/api/v1/erp/pu/returns", perm: "pu:return", pk: "return_id", noCol: "return_no",
    titleKey: "returnTitle", descKey: "returnDesc", newKey: "newReturn", editKey: "editReturn",
    statusPrefix: "ret", statuses: ["DRAFT", "CONFIRMED", "COMPLETED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", CONFIRMED: "tag--info", COMPLETED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { return_no: "colReturnNo", return_date: "colReturnDate", return_reason: "colReturnReason", return_quantity: "colReturnQty", amount_excluding_tax: "colAmountExclTax", line_count: "colLines", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", unit: "colUnit", unit_price: "colUnitPrice", tax_rate: "colTaxRate" },
    columns: [
      { col: "return_no", mono: true, label: "colReturnNo" },
      { col: "vendor_name", label: "colVendor" },
      { col: "return_date", kind: "date", label: "colReturnDate" },
      { col: "total_amount", kind: "money", label: "colTotalAmount" },
      { col: "amount_excluding_tax", kind: "money", label: "colAmountExclTax" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "vendor_id", kind: "vendor", required: true },
      { col: "return_date", kind: "date", required: true, def: todayStr() },
      { col: "return_reason", kind: "text" },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "returnLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "return_quantity", kind: "qty", required: true, def: "1" },
        { col: "unit_price", kind: "money", def: "0" },
        { col: "tax_rate", kind: "rate", def: "13" },
        { col: "return_reason", kind: "text" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "unit", label: "colUnit" },
        { col: "return_quantity", kind: "qty", label: "colReturnQty" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "tax_rate", kind: "rate", label: "colTaxRate" },
        { col: "amount_excluding_tax", kind: "money", label: "colAmountExclTax" },
        { col: "tax_amount", kind: "money", label: "colTaxAmount" },
        { col: "amount", kind: "money", label: "colLineAmount" },
      ],
    },
    actions: [
      { name: "confirm", from: ["DRAFT"], label: "docConfirm", kind: "ok" },
      { name: "complete", from: ["CONFIRMED"], label: "docComplete", kind: "ok" },
      { name: "cancel", from: ["DRAFT", "CONFIRMED"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/evaluation/index", api: "/api/v1/erp/pu/evaluations", perm: "pu:evaluation", pk: "evaluation_id",
    titleKey: "evalTitle", descKey: "evalDesc", newKey: "newEval", editKey: "editEval",
    labels: { vendor_id: "colVendor", eval_period: "colEvalPeriod", delivery_rate: "colDeliveryRate", quality_rate: "colQualityRate", price_score: "colPriceScore", total_score: "colTotalScore", eval_level: "colEvalLevel", total_orders: "colTotalOrders", on_time_orders: "colOnTimeOrders", total_received_qty: "colTotalReceivedQty", qualified_qty: "colQualifiedQty", return_qty: "colReturnQty" },
    columns: [
      { col: "vendor_name", label: "colVendor" },
      { col: "eval_period", label: "colEvalPeriod" },
      { col: "delivery_rate", kind: "qty", label: "colDeliveryRate" },
      { col: "quality_rate", kind: "qty", label: "colQualityRate" },
      { col: "total_score", kind: "qty", label: "colTotalScore" },
      { col: "eval_level", label: "colEvalLevel" },
    ],
    fields: [
      { col: "vendor_id", kind: "vendor", required: true },
      { col: "eval_period", kind: "text", required: true },
      { col: "delivery_rate", kind: "number" },
      { col: "quality_rate", kind: "number" },
      { col: "price_score", kind: "number" },
      { col: "total_score", kind: "number" },
      { col: "eval_level", kind: "text" },
      { col: "total_orders", kind: "number" },
      { col: "on_time_orders", kind: "number" },
      { col: "total_received_qty", kind: "number" },
      { col: "qualified_qty", kind: "number" },
      { col: "return_qty", kind: "number" },
      { col: "remark", kind: "text", full: true },
    ],
  });

  // ---------- 单据规格：其他入库 / 其他出库 / 调拨 / 批次 ----------
  registerDoc({
    route: "erp/misc_recpt/index", api: "/api/v1/erp/wm/misc-recpts", perm: "wm:recpt", pk: "recpt_id", noCol: "recpt_code",
    titleKey: "miscRecptTitle", descKey: "miscRecptDesc", newKey: "newMiscRecpt", editKey: "editMiscRecpt",
    statusPrefix: "recpt", statuses: ["DRAFT", "CONFIRMED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", CONFIRMED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { recpt_code: "colRecptCode", recpt_type: "colRecptType", recpt_date: "colRecptDate", warehouse_id: "colWarehouse", line_count: "colLines", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", base_uom_name: "colUnit", quantity: "colQuantity", unit_price: "colUnitPrice", amount: "colLineAmount" },
    columns: [
      { col: "recpt_code", mono: true, label: "colRecptCode" },
      { col: "recpt_type", label: "colRecptType" },
      { col: "warehouse_name", label: "colWarehouse" },
      { col: "recpt_date", kind: "date", label: "colRecptDate" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "recpt_type", kind: "text", def: "OTHER" },
      { col: "warehouse_id", kind: "warehouse", required: true },
      { col: "recpt_date", kind: "date", required: true, def: todayStr() },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "docLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "quantity", kind: "qty", required: true, def: "1" },
        { col: "unit_price", kind: "money", def: "0" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "material_spec", label: "colSpec" },
        { col: "base_uom_name", label: "colUnit" },
        { col: "quantity", kind: "qty", label: "colQuantity" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "amount", kind: "money", label: "colLineAmount" },
        { col: "remark", label: "colRemark" },
      ],
    },
    actions: [
      { name: "confirm", from: ["DRAFT"], label: "docConfirm", kind: "ok" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/misc_issue/index", api: "/api/v1/erp/wm/misc-issues", perm: "wm:issue", pk: "issue_id", noCol: "issue_code",
    titleKey: "miscIssueTitle", descKey: "miscIssueDesc", newKey: "newMiscIssue", editKey: "editMiscIssue",
    statusPrefix: "miscIssue", statuses: ["DRAFT", "CONFIRMED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", CONFIRMED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { issue_code: "colIssueCode", issue_type: "colIssueType", issue_date: "colIssueDate", warehouse_id: "colWarehouse", line_count: "colLines", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", base_uom_name: "colUnit", quantity: "colQuantity", unit_price: "colUnitPrice", amount: "colLineAmount" },
    columns: [
      { col: "issue_code", mono: true, label: "colIssueCode" },
      { col: "issue_type", label: "colIssueType" },
      { col: "warehouse_name", label: "colWarehouse" },
      { col: "issue_date", kind: "date", label: "colIssueDate" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "issue_type", kind: "text", def: "OTHER" },
      { col: "warehouse_id", kind: "warehouse", required: true },
      { col: "issue_date", kind: "date", required: true, def: todayStr() },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "docLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "quantity", kind: "qty", required: true, def: "1" },
        { col: "unit_price", kind: "money", def: "0" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "material_spec", label: "colSpec" },
        { col: "base_uom_name", label: "colUnit" },
        { col: "quantity", kind: "qty", label: "colQuantity" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "amount", kind: "money", label: "colLineAmount" },
        { col: "remark", label: "colRemark" },
      ],
    },
    actions: [
      { name: "confirm", from: ["DRAFT"], label: "docConfirm", kind: "ok" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/transfer/index", api: "/api/v1/erp/wm/transfers", perm: "wm:transfer", pk: "transfer_id", noCol: "transfer_no",
    titleKey: "transferTitle", descKey: "transferDesc", newKey: "newTransfer", editKey: "editTransfer",
    statusPrefix: "transfer", statuses: ["DRAFT", "EXECUTED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", EXECUTED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { transfer_no: "colTransferNo", from_warehouse_id: "colFromWarehouse", to_warehouse_id: "colToWarehouse", from_warehouse_name: "colFromWarehouse", to_warehouse_name: "colToWarehouse", transfer_type: "colTransferType", operator_name: "colOperator", transfer_date: "colTransferDate", execute_date: "colExecuteDate", total_quantity: "colTotalQuantity", line_count: "colLines", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", base_uom_name: "colUnit", quantity: "colQuantity" },
    columns: [
      { col: "transfer_no", mono: true, label: "colTransferNo" },
      { col: "from_warehouse_name", label: "colFromWarehouse" },
      { col: "to_warehouse_name", label: "colToWarehouse" },
      { col: "total_quantity", kind: "qty", label: "colTotalQuantity" },
      { col: "transfer_date", kind: "date", label: "colTransferDate" },
      { col: "execute_date", kind: "date", label: "colExecuteDate" },
    ],
    fields: [
      { col: "from_warehouse_id", kind: "warehouse", required: true, show: "from_warehouse_name" },
      { col: "to_warehouse_id", kind: "warehouse", required: true, show: "to_warehouse_name" },
      { col: "transfer_type", kind: "text", def: "NORMAL" },
      { col: "operator_name", kind: "text" },
      { col: "transfer_date", kind: "date", required: true, def: todayStr() },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "docLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "quantity", kind: "qty", required: true, def: "1" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "material_spec", label: "colSpec" },
        { col: "base_uom_name", label: "colUnit" },
        { col: "quantity", kind: "qty", label: "colQuantity" },
        { col: "remark", label: "colRemark" },
      ],
    },
    actions: [
      { name: "execute", from: ["DRAFT"], label: "docExecute", kind: "ok" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/batch/index", api: "/api/v1/erp/wm/batches", perm: "wm:batch", pk: "batch_id",
    titleKey: "batchTitle", descKey: "batchDesc", newKey: "newBatch", editKey: "editBatch",
    labels: { batch_code: "colBatchCode", material_id: "colMaterialName", material_code: "colMaterialCode", material_name: "colMaterialName", warehouse_id: "colWarehouse", production_date: "colProductionDate", expiry_date: "colExpiryDate", quantity: "colQuantity", received_qty: "colReceivedQty", issued_qty: "colIssuedQty", qc_status: "colQcStatus" },
    columns: [
      { col: "batch_code", mono: true, label: "colBatchCode" },
      { col: "material_code", label: "colMaterialCode" },
      { col: "material_name", label: "colMaterialName" },
      { col: "warehouse_name", label: "colWarehouse" },
      { col: "quantity", kind: "qty", label: "colQuantity" },
      { col: "production_date", kind: "date", label: "colProductionDate" },
      { col: "expiry_date", kind: "date", label: "colExpiryDate" },
    ],
    fields: [
      { col: "batch_code", kind: "text", required: true },
      { col: "material_id", kind: "material", required: true },
      { col: "warehouse_id", kind: "warehouse" },
      { col: "production_date", kind: "date" },
      { col: "expiry_date", kind: "date" },
      { col: "quantity", kind: "number" },
      { col: "received_qty", kind: "number" },
      { col: "issued_qty", kind: "number" },
      { col: "qc_status", kind: "text", def: "PENDING" },
      { col: "remark", kind: "text", full: true },
    ],
  });

  // ==================== 库存盘点 ====================
  var countState = { page: 1, keyword: "", status: "" };
  var COUNT_TAG = { DRAFT: "tag--muted", COMPLETED: "tag--ok", CANCELLED: "tag--muted" };

  async function renderCounts(container) {
    var query = "?page=" + countState.page + "&pageSize=10&keyword=" + encodeURIComponent(countState.keyword) + "&status=" + encodeURIComponent(countState.status);
    var body = await api("GET", "/api/v1/erp/wm/counts" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && countState.page > 1) { countState.page = 1; return renderCounts(container); }
    var reload = function () { return renderCounts(container); };

    var rows = items.map(function (r) {
      var status = String(r.status || "");
      var base = ' data-id="' + esc(r.plan_id) + '">';
      var actions = '<button type="button" class="btn-link" data-act="detail"' + base + esc(t("detail")) + "</button>";
      if (status === "DRAFT") {
        if (can("wm:count:edit")) actions += '<button type="button" class="btn-link" data-act="edit"' + base + esc(t("edit")) + "</button>";
        if (can("wm:count:cancel")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="cancel"' + base + esc(t("docCancel")) + "</button>";
        if (can("wm:count:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete"' + base + esc(t("delete")) + "</button>";
      }
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.plan_code) + "</td>" +
        "<td>" + esc(r.plan_name || "—") + "</td>" +
        "<td>" + esc(r.warehouse_name || "—") + "</td>" +
        '<td class="num">' + esc(root.formatDate(r.planned_date)) + "</td>" +
        '<td class="num">' + esc(r.line_count === null || r.line_count === undefined ? 0 : r.line_count) + "</td>" +
        '<td><span class="tag ' + (COUNT_TAG[status] || "tag--muted") + '">' + esc(tEnum("taking", status)) + "</span></td>" +
        '<td class="actions-cell">' + actions + "</td></tr>"
      );
    }).join("");

    var statusOptions = [{ value: "", label: t("allStatus") }].concat(["DRAFT", "COMPLETED", "CANCELLED"].map(function (v) { return { value: v, label: tEnum("taking", v) }; }));
    container.innerHTML =
      pageHead(t("countTitle"), t("countDesc"), can("wm:count:add") ? '<button type="button" class="btn btn--primary" id="cnt-new-btn">' + esc(t("newCount")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="cnt-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(countState.keyword) + '">' +
      selectHtml("cnt-status", statusOptions, countState.status) +
      '<button type="button" class="btn" id="cnt-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="cnt-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colPlanCode")) + "</th><th>" + esc(t("colPlanName")) + "</th><th>" + esc(t("colWarehouse")) + '</th><th class="num">' + esc(t("colPlannedDate")) + '</th><th class="num">' + esc(t("colLines")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" + pagerHtml("cnt", countState.page, pages, total) + "</section>";

    container.querySelector("#cnt-status").addEventListener("change", function (event) { countState.status = event.target.value; countState.page = 1; reload(); });
    var searchInput = container.querySelector("#cnt-search");
    var doSearch = function () { countState.keyword = searchInput.value.trim(); countState.page = 1; reload(); };
    container.querySelector("#cnt-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) { if (event.key === "Enter") doSearch(); });
    container.querySelector("#cnt-reset-btn").addEventListener("click", function () { countState.keyword = ""; countState.status = ""; countState.page = 1; reload(); });
    container.querySelector("#cnt-prev").addEventListener("click", function () { if (countState.page > 1) { countState.page -= 1; reload(); } });
    container.querySelector("#cnt-next").addEventListener("click", function () { if (countState.page < pages) { countState.page += 1; reload(); } });
    var newBtn = container.querySelector("#cnt-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openCountEditor(null, reload); });

    var byId = {};
    items.forEach(function (r) { byId[String(r.plan_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = byId[String(id)];
        try {
          if (act === "detail") await openCountDetail(id, reload);
          else if (act === "edit") await openCountEditor(row, reload);
          else if (act === "cancel") {
            if (!(await root.confirm(t("docActionConfirm", { action: t("docCancel") }), t("docCancel"), true))) return;
            await api("POST", "/api/v1/erp/wm/counts/" + id + "/actions/cancel");
            root.toast(t("docActionDone"), "success");
            await reload();
          } else if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/counts/" + id);
            root.toast(t("deletedOk"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openCountEditor(row, onDone) {
    var options = await fetchOptions(true);
    var isEdit = !!row;
    var detail = isEdit ? (await api("GET", "/api/v1/erp/wm/counts/" + row.plan_id)).data || {} : null;
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("colPlanName"), '<input class="input" id="cnt-name" value="' + esc(detail ? detail.plan_name || "" : "") + '">', { required: true }) +
      fieldHtml(t("colWarehouse"), selectHtml("cnt-wh", docOptions(options, "warehouse"), detail ? detail.warehouse_id : ""), { required: true }) +
      fieldHtml(t("colPlannedDate"), '<input class="input" type="date" id="cnt-date" value="' + esc(detail && detail.planned_date ? String(detail.planned_date).slice(0, 10) : todayStr()) + '">', { required: true }) +
      fieldHtml(t("colRemark"), '<input class="input" id="cnt-remark" value="' + esc(detail ? detail.remark || "" : "") + '">', { full: true }) +
      "</div>" +
      '<p class="modal-error" id="cnt-error"></p>';
    root.openModal({
      title: isEdit ? t("editCount") : t("newCount"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "cnt-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#cnt-error");
            errEl.textContent = "";
            var payload = {
              planName: h.body.querySelector("#cnt-name").value.trim(),
              warehouseId: h.body.querySelector("#cnt-wh").value,
              plannedDate: h.body.querySelector("#cnt-date").value,
              remark: h.body.querySelector("#cnt-remark").value.trim(),
            };
            if (!payload.planName || !payload.warehouseId) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/wm/counts/" + row.plan_id, payload);
              else await api("POST", "/api/v1/erp/wm/counts", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  async function openCountDetail(planId, onListDone) {
    var detail = (await api("GET", "/api/v1/erp/wm/counts/" + planId)).data || {};
    var status = String(detail.status || "");
    var draft = status === "DRAFT";
    var editable = draft && can("wm:count:edit");
    var lines = Array.isArray(detail.lines) ? detail.lines : [];
    var rowsHtml = lines.length
      ? lines.map(function (l) {
          var actual = l.actual_quantity === null || l.actual_quantity === undefined ? 0 : Number(l.actual_quantity);
          var actualCell = editable
            ? '<input class="input input--num cnt-actual" data-id="' + esc(l.line_id) + '" inputmode="decimal" value="' + esc(formatQty(actual)) + '">'
            : esc(formatQty(actual));
          return (
            "<tr>" +
            '<td class="mono">' + esc(l.material_code || "—") + "</td>" +
            "<td>" + esc(l.material_name || "—") + "</td>" +
            "<td>" + esc(l.material_spec || "—") + "</td>" +
            "<td>" + esc(l.location_code || "—") + "</td>" +
            '<td class="num">' + esc(formatQty(l.book_quantity)) + "</td>" +
            '<td class="num">' + actualCell + "</td>" +
            '<td class="num">' + esc(formatQty(l.difference_quantity)) + "</td>" +
            '<td><span class="tag tag--muted">' + esc(tEnum("countLine", l.status)) + "</span></td></tr>"
          );
        }).join("")
      : '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>";

    var html =
      '<div class="detail-grid">' +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colPlanCode")) + '</span><span class="detail-value mono">' + esc(detail.plan_code || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value"><span class="tag ' + (COUNT_TAG[status] || "tag--muted") + '">' + esc(tEnum("taking", status)) + "</span></span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colPlanName")) + '</span><span class="detail-value">' + esc(detail.plan_name || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colWarehouse")) + '</span><span class="detail-value">' + esc(detail.warehouse_name || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colPlannedDate")) + '</span><span class="detail-value">' + esc(root.formatDate(detail.planned_date)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colRemark")) + '</span><span class="detail-value">' + esc(detail.remark || "—") + "</span></div>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colSpec")) + "</th><th>" + esc(t("colLocation")) + '</th><th class="num">' + esc(t("colBookQty")) + '</th><th class="num">' + esc(t("colActualQty")) + '</th><th class="num">' + esc(t("colDifferenceQty")) + "</th><th>" + esc(t("colStatus")) + "</th>" +
      "</tr></thead><tbody>" + rowsHtml + "</tbody></table></div>" +
      '<p class="modal-error" id="cnt-detail-error"></p>';

    var footer = [{ label: t("close"), onClick: function (h) { h.close(); } }];
    if (draft && can("wm:count:load")) {
      footer.push({
        label: t("docLoad"),
        id: "cnt-load",
        onClick: async function (h, btn) {
          btn.disabled = true;
          try {
            await api("POST", "/api/v1/erp/wm/counts/" + planId + "/actions/load");
            root.toast(t("docActionDone"), "success");
            h.close();
            if (onListDone) await onListDone();
            await openCountDetail(planId, onListDone);
          } catch (error) { h.body.querySelector("#cnt-detail-error").textContent = error.message; } finally { btn.disabled = false; }
        },
      });
    }
    if (editable) {
      footer.push({
        label: t("save"),
        id: "cnt-save-lines",
        onClick: async function (h, btn) {
          var errEl = h.body.querySelector("#cnt-detail-error");
          errEl.textContent = "";
          var payloadLines = [];
          var bad = false;
          Array.prototype.forEach.call(h.body.querySelectorAll(".cnt-actual"), function (input) {
            var raw = input.value.trim();
            if (raw === "" || !isNumber(raw) || Number(raw) < 0) bad = true;
            payloadLines.push({ lineId: input.getAttribute("data-id"), actualQuantity: raw === "" ? "0" : raw });
          });
          if (bad) { errEl.textContent = t("billLineInvalid"); return; }
          btn.disabled = true;
          try {
            await api("PUT", "/api/v1/erp/wm/counts/" + planId + "/lines", { lines: payloadLines });
            root.toast(t("savedOk"), "success");
            h.close();
            if (onListDone) await onListDone();
            await openCountDetail(planId, onListDone);
          } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
        },
      });
    }
    if (draft && can("wm:count:post")) {
      footer.push({
        label: t("docPost"),
        kind: "primary",
        id: "cnt-post",
        onClick: async function (h, btn) {
          var errEl = h.body.querySelector("#cnt-detail-error");
          errEl.textContent = "";
          if (!(await root.confirm(t("docActionConfirm", { action: t("docPost") }), t("docPost"), true))) return;
          btn.disabled = true;
          try {
            await api("POST", "/api/v1/erp/wm/counts/" + planId + "/actions/post");
            root.toast(t("docActionDone"), "success");
            h.close();
            if (onListDone) await onListDone();
          } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
        },
      });
    }
    root.openModal({ title: t("countTitle") + " · " + (detail.plan_code || ""), size: "xl", body: html, footer: footer });
  }

  // ==================== 库存预警 ====================
  var alertState = { page: 1, keyword: "", handled: "" };

  async function renderAlerts(container) {
    var query = "?page=" + alertState.page + "&pageSize=10&keyword=" + encodeURIComponent(alertState.keyword) + "&status=" + encodeURIComponent(alertState.handled);
    var body = await api("GET", "/api/v1/erp/wm/alerts" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && alertState.page > 1) { alertState.page = 1; return renderAlerts(container); }
    var reload = function () { return renderAlerts(container); };

    var rows = items.map(function (r) {
      var handled = Number(r.handled_flag) === 1;
      var base = ' data-id="' + esc(r.alert_id) + '">';
      var actions = '<button type="button" class="btn-link" data-act="detail"' + base + esc(t("detail")) + "</button>";
      if (can("wm:alert:edit")) actions += '<button type="button" class="btn-link" data-act="edit"' + base + esc(t("edit")) + "</button>";
      if (!handled && can("wm:alert:handle")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="handle"' + base + esc(t("docHandle")) + "</button>";
      if (can("wm:alert:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete"' + base + esc(t("delete")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.material_code || "—") + "</td>" +
        "<td>" + esc(r.material_name || "—") + "</td>" +
        "<td>" + esc(r.warehouse_name || "—") + "</td>" +
        '<td class="num">' + esc(formatQty(r.current_qty)) + "</td>" +
        '<td class="num">' + esc(formatQty(r.safety_stock)) + "</td>" +
        '<td class="num">' + esc(formatQty(r.min_stock)) + " / " + esc(formatQty(r.max_stock)) + "</td>" +
        "<td>" + esc(r.alert_type || "—") + "</td>" +
        "<td>" + esc(r.alert_level || "—") + "</td>" +
        '<td><span class="tag ' + (handled ? "tag--ok" : "tag--warn") + '">' + esc(handled ? t("defaultYes") : t("defaultNo")) + "</span></td>" +
        '<td class="actions-cell">' + actions + "</td></tr>"
      );
    }).join("");

    var handledOptions = [{ value: "", label: t("allStatus") }, { value: "0", label: t("defaultNo") }, { value: "1", label: t("defaultYes") }];
    container.innerHTML =
      pageHead(t("alertTitle"), t("alertDesc"), can("wm:alert:add") ? '<button type="button" class="btn btn--primary" id="alt-new-btn">' + esc(t("newAlert")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="alt-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(alertState.keyword) + '">' +
      selectHtml("alt-handled", handledOptions, alertState.handled) +
      '<button type="button" class="btn" id="alt-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="alt-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colWarehouse")) + '</th><th class="num">' + esc(t("colCurrentQty")) + '</th><th class="num">' + esc(t("colSafetyStock")) + '</th><th class="num">' + esc(t("colMinStock")) + " / " + esc(t("colMaxStock")) + "</th><th>" + esc(t("colAlertType")) + "</th><th>" + esc(t("colAlertLevel")) + "</th><th>" + esc(t("colHandled")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="10" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" + pagerHtml("alt", alertState.page, pages, total) + "</section>";

    container.querySelector("#alt-handled").addEventListener("change", function (event) { alertState.handled = event.target.value; alertState.page = 1; reload(); });
    var searchInput = container.querySelector("#alt-search");
    var doSearch = function () { alertState.keyword = searchInput.value.trim(); alertState.page = 1; reload(); };
    container.querySelector("#alt-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) { if (event.key === "Enter") doSearch(); });
    container.querySelector("#alt-reset-btn").addEventListener("click", function () { alertState.keyword = ""; alertState.handled = ""; alertState.page = 1; reload(); });
    container.querySelector("#alt-prev").addEventListener("click", function () { if (alertState.page > 1) { alertState.page -= 1; reload(); } });
    container.querySelector("#alt-next").addEventListener("click", function () { if (alertState.page < pages) { alertState.page += 1; reload(); } });
    var newBtn = container.querySelector("#alt-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openAlertEditor(null, reload); });

    var byId = {};
    items.forEach(function (r) { byId[String(r.alert_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = byId[String(id)];
        try {
          if (act === "detail") await openDocDetail(ALERT_SPEC, id);
          else if (act === "edit") await openAlertEditor(row, reload);
          else if (act === "handle") {
            if (!(await root.confirm(t("docActionConfirm", { action: t("docHandle") }), t("docHandle")))) return;
            await api("POST", "/api/v1/erp/wm/alerts/" + id + "/actions/handle", { handledRemark: "" });
            root.toast(t("docActionDone"), "success");
            await reload();
          } else if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/alerts/" + id);
            root.toast(t("deletedOk"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  var ALERT_SPEC = {
    api: "/api/v1/erp/wm/alerts", pk: "alert_id", titleKey: "alertTitle",
    fields: [
      { col: "material_id", kind: "material", label: "colMaterialName", show: "material_name" },
      { col: "warehouse_id", kind: "warehouse", label: "colWarehouse", show: "warehouse_name" },
      { col: "current_qty", kind: "number", label: "colCurrentQty", show: "current_qty" },
      { col: "safety_stock", kind: "number", label: "colSafetyStock", show: "safety_stock" },
      { col: "min_stock", kind: "number", label: "colMinStock", show: "min_stock" },
      { col: "max_stock", kind: "number", label: "colMaxStock", show: "max_stock" },
      { col: "alert_type", kind: "text", label: "colAlertType", show: "alert_type" },
      { col: "alert_level", kind: "text", label: "colAlertLevel", show: "alert_level" },
      { col: "handled_flag", kind: "flag", label: "colHandled", show: "handled_flag" },
      { col: "handled_time", kind: "date", label: "colHandledTime", show: "handled_time" },
      { col: "handled_remark", kind: "text", label: "colHandledRemark", show: "handled_remark" },
      { col: "remark", kind: "text", label: "colRemark", show: "remark" },
    ],
  };

  async function openAlertEditor(row, onDone) {
    var options = await fetchOptions(true);
    var isEdit = !!row;
    var detail = isEdit ? (await api("GET", "/api/v1/erp/wm/alerts/" + row.alert_id)).data || {} : null;
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("colMaterialName"), selectHtml("alt-material", docOptions(options, "material"), detail ? detail.material_id : ""), { required: true }) +
      fieldHtml(t("colWarehouse"), selectHtml("alt-wh", docOptions(options, "warehouse"), detail ? detail.warehouse_id : "")) +
      fieldHtml(t("colSafetyStock"), '<input class="input input--num" id="alt-safety" inputmode="decimal" value="' + esc(detail && detail.safety_stock !== null && detail.safety_stock !== undefined ? formatQty(detail.safety_stock) : "") + '">') +
      fieldHtml(t("colMinStock"), '<input class="input input--num" id="alt-min" inputmode="decimal" value="' + esc(detail && detail.min_stock !== null && detail.min_stock !== undefined ? formatQty(detail.min_stock) : "") + '">') +
      fieldHtml(t("colMaxStock"), '<input class="input input--num" id="alt-max" inputmode="decimal" value="' + esc(detail && detail.max_stock !== null && detail.max_stock !== undefined ? formatQty(detail.max_stock) : "") + '">') +
      fieldHtml(t("colAlertType"), selectHtml("alt-type", [{ value: "LOW", label: "LOW" }, { value: "HIGH", label: "HIGH" }, { value: "OUT", label: "OUT" }], detail ? detail.alert_type || "LOW" : "LOW")) +
      fieldHtml(t("colAlertLevel"), selectHtml("alt-level", [{ value: "NORMAL", label: "NORMAL" }, { value: "WARN", label: "WARN" }, { value: "CRITICAL", label: "CRITICAL" }], detail ? detail.alert_level || "NORMAL" : "NORMAL")) +
      fieldHtml(t("colRemark"), '<input class="input" id="alt-remark" value="' + esc(detail ? detail.remark || "" : "") + '">', { full: true }) +
      "</div>" +
      '<p class="modal-error" id="alt-error"></p>';
    root.openModal({
      title: isEdit ? t("editAlert") : t("newAlert"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "alt-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#alt-error");
            errEl.textContent = "";
            var materialId = h.body.querySelector("#alt-material").value;
            if (!materialId) { errEl.textContent = t("billRequired"); return; }
            var payload = {
              materialId: materialId,
              warehouseId: h.body.querySelector("#alt-wh").value,
              safetyStock: h.body.querySelector("#alt-safety").value.trim(),
              minStock: h.body.querySelector("#alt-min").value.trim(),
              maxStock: h.body.querySelector("#alt-max").value.trim(),
              alertType: h.body.querySelector("#alt-type").value,
              alertLevel: h.body.querySelector("#alt-level").value,
              remark: h.body.querySelector("#alt-remark").value.trim(),
            };
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/wm/alerts/" + row.alert_id, payload);
              else await api("POST", "/api/v1/erp/wm/alerts", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  root.registerPage("erp/count/index", renderCounts);
  root.registerPage("erp/alert/index", renderAlerts);

  // ==================== 销售完整版：报价单 / 销售合同 / 价格表 / 销售退货 / 销售发票核销 ====================
  registerDoc({
    route: "erp/quotation/index", api: "/api/v1/erp/so/quotations", perm: "so:quotation", pk: "quotation_id", noCol: "quotation_no",
    titleKey: "quotationTitle", descKey: "quotationDesc", newKey: "newQuotation", editKey: "editQuotation",
    statusPrefix: "quotation", statuses: ["DRAFT", "SENT", "ACCEPTED", "REJECTED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", SENT: "tag--info", ACCEPTED: "tag--ok", REJECTED: "tag--danger", CANCELLED: "tag--muted" },
    labels: { quotation_no: "colQuotationNo", client_id: "colClientName", sales_rep_name: "colSalesRep", quotation_date: "colQuotationDate", valid_until: "colValidUntil", exchange_rate: "colExchangeRate", payment_terms: "colPaymentTerms", delivery_terms: "colDeliveryTerms", remark: "colRemark", total_amount: "colTotalAmount", tax_amount: "colTaxAmount", line_count: "colLines", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", base_uom_name: "colUnit", quantity: "colQuantity", unit_price: "colUnitPrice", tax_rate: "colTaxRate", amount: "colAmountExclTax", delivery_date: "colDeliveryDate" },
    columns: [
      { col: "quotation_no", mono: true, label: "colQuotationNo" },
      { col: "client_name", label: "colClientName" },
      { col: "quotation_date", kind: "date", label: "colQuotationDate" },
      { col: "total_amount", kind: "money", label: "colTotalAmount" },
      { col: "tax_amount", kind: "money", label: "colTaxAmount" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "client_id", kind: "client", required: true },
      { col: "sales_rep_name", kind: "text" },
      { col: "quotation_date", kind: "date", required: true, def: todayStr() },
      { col: "valid_until", kind: "date" },
      { col: "currency", kind: "text", def: "CNY" },
      { col: "exchange_rate", kind: "number", def: "1" },
      { col: "payment_terms", kind: "text" },
      { col: "delivery_terms", kind: "text" },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "quotationLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "quantity", kind: "qty", required: true, def: "1" },
        { col: "unit_price", kind: "money", def: "0" },
        { col: "tax_rate", kind: "rate", def: "13" },
        { col: "delivery_date", kind: "date" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "material_spec", label: "colSpec" },
        { col: "base_uom_name", label: "colUnit" },
        { col: "quantity", kind: "qty", label: "colQuantity" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "tax_rate", kind: "rate", label: "colTaxRate" },
        { col: "amount", kind: "money", label: "colAmountExclTax" },
        { col: "tax_amount", kind: "money", label: "colTaxAmount" },
        { col: "delivery_date", kind: "date", label: "colDeliveryDate" },
        { col: "remark", label: "colRemark" },
      ],
    },
    actions: [
      { name: "send", from: ["DRAFT"], label: "docSend", kind: "ok" },
      { name: "accept", from: ["SENT"], label: "docAccept", kind: "ok" },
      { name: "reject", from: ["SENT"], label: "docReject", kind: "warn" },
      { name: "cancel", from: ["DRAFT", "SENT", "REJECTED"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/so_contract/index", api: "/api/v1/erp/so/contracts", perm: "so:contract", pk: "contract_id", noCol: "contract_no",
    titleKey: "scontractTitle", descKey: "scontractDesc", newKey: "newScontract", editKey: "editScontract",
    statusPrefix: "scontract", statuses: ["DRAFT", "ACTIVE", "COMPLETED", "TERMINATED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", ACTIVE: "tag--info", COMPLETED: "tag--ok", TERMINATED: "tag--warn", CANCELLED: "tag--muted" },
    labels: { contract_no: "colContractNo", contract_name: "colContractName", contract_type: "colContractType", client_id: "colClientName", sign_date: "colSignDate", effective_date: "colEffectiveDate", expiry_date: "colExpiryDate", payment_terms: "colPaymentTerms", sales_rep_name: "colSalesRep", remark: "colRemark", total_amount: "colTotalAmount", tax_amount: "colTaxAmount", line_count: "colLines", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", unit: "colUnit", quantity: "colQuantity", unit_price: "colUnitPrice", line_amount: "colLineAmount", tax_rate: "colTaxRate", delivery_date: "colDeliveryDate" },
    columns: [
      { col: "contract_no", mono: true, label: "colContractNo" },
      { col: "contract_name", label: "colContractName" },
      { col: "client_name", label: "colClientName" },
      { col: "total_amount", kind: "money", label: "colTotalAmount" },
      { col: "sign_date", kind: "date", label: "colSignDate" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "contract_name", kind: "text", required: true },
      { col: "client_id", kind: "client", required: true },
      { col: "contract_type", kind: "text" },
      { col: "sign_date", kind: "date", required: true, def: todayStr() },
      { col: "effective_date", kind: "date" },
      { col: "expiry_date", kind: "date" },
      { col: "currency", kind: "text", def: "CNY" },
      { col: "payment_terms", kind: "text" },
      { col: "sales_rep_name", kind: "text" },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "scontractLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "quantity", kind: "qty", required: true, def: "1" },
        { col: "unit_price", kind: "money", def: "0" },
        { col: "tax_rate", kind: "rate", def: "13" },
        { col: "delivery_date", kind: "date" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "material_spec", label: "colSpec" },
        { col: "unit", label: "colUnit" },
        { col: "quantity", kind: "qty", label: "colQuantity" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "tax_rate", kind: "rate", label: "colTaxRate" },
        { col: "line_amount", kind: "money", label: "colLineAmount" },
        { col: "tax_amount", kind: "money", label: "colTaxAmount" },
        { col: "delivery_date", kind: "date", label: "colDeliveryDate" },
        { col: "remark", label: "colRemark" },
      ],
    },
    actions: [
      { name: "activate", from: ["DRAFT"], label: "docActivate", kind: "ok" },
      { name: "complete", from: ["ACTIVE"], label: "docComplete", kind: "ok" },
      { name: "terminate", from: ["ACTIVE"], label: "docTerminate", kind: "warn" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/price_list/index", api: "/api/v1/erp/so/price-lists", perm: "so:price_list", pk: "price_list_id",
    titleKey: "pricelistTitle", descKey: "pricelistDesc", newKey: "newPricelist", editKey: "editPricelist",
    statusPrefix: "pricelist", statuses: ["DRAFT", "ACTIVE", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", ACTIVE: "tag--info", CANCELLED: "tag--muted" },
    labels: { list_code: "colListCode", list_name: "colListName", list_type: "colListType", client_id: "colClientName", client_name: "colClientName", priority: "colPriority", valid_from: "colValidFrom", valid_to: "colValidTo", unit_price: "colUnitPrice", min_qty: "colMinQty", max_qty: "colMaxQty", discount_rate: "colDiscountRate", material_id: "colMaterialName", material_code: "colMaterialCode", material_name: "colMaterialName", line_count: "colLines" },
    columns: [
      { col: "list_code", mono: true, label: "colListCode" },
      { col: "list_name", label: "colListName" },
      { col: "list_type", label: "colListType" },
      { col: "client_name", label: "colClientName" },
      { col: "valid_from", kind: "date", label: "colValidFrom" },
      { col: "valid_to", kind: "date", label: "colValidTo" },
      { col: "priority", kind: "qty", label: "colPriority" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "list_code", kind: "text", required: true },
      { col: "list_name", kind: "text", required: true },
      { col: "list_type", kind: "text", def: "GENERAL", required: true },
      { col: "client_id", kind: "client" },
      { col: "currency", kind: "text", def: "CNY" },
      { col: "priority", kind: "number", def: "1" },
      { col: "valid_from", kind: "date", required: true, def: todayStr() },
      { col: "valid_to", kind: "date" },
    ],
    lines: {
      labelKey: "pricelistLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "unit_price", kind: "money", required: true, def: "0" },
        { col: "min_qty", kind: "qty", def: "0" },
        { col: "max_qty", kind: "qty", def: "0" },
        { col: "discount_rate", kind: "rate", def: "0" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "min_qty", kind: "qty", label: "colMinQty" },
        { col: "max_qty", kind: "qty", label: "colMaxQty" },
        { col: "discount_rate", kind: "rate", label: "colDiscountRate" },
      ],
    },
    actions: [
      { name: "activate", from: ["DRAFT"], label: "docActivate", kind: "ok" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/sreturn/index", api: "/api/v1/erp/so/returns", perm: "so:return", pk: "return_id", noCol: "return_no",
    titleKey: "sreturnTitle", descKey: "sreturnDesc", newKey: "newSreturn", editKey: "editSreturn",
    statusPrefix: "sreturn", statuses: ["DRAFT", "CONFIRMED", "COMPLETED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", CONFIRMED: "tag--info", COMPLETED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { return_no: "colReturnNo", client_id: "colClientName", sales_rep_name: "colSalesRep", return_date: "colReturnDate", return_type: "colReturnType", return_reason: "colReturnReason", warehouse_id: "colWarehouse", remark: "colRemark", total_amount: "colTotalAmount", tax_amount: "colTaxAmount", refund_amount: "colRefundAmount", line_count: "colLines", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", base_uom_name: "colUnit", return_quantity: "colReturnQty", unit_price: "colUnitPrice", tax_rate: "colTaxRate", amount: "colAmountExclTax" },
    columns: [
      { col: "return_no", mono: true, label: "colReturnNo" },
      { col: "client_name", label: "colClientName" },
      { col: "return_date", kind: "date", label: "colReturnDate" },
      { col: "return_type", label: "colReturnType" },
      { col: "total_amount", kind: "money", label: "colTotalAmount" },
      { col: "tax_amount", kind: "money", label: "colTaxAmount" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "client_id", kind: "client", required: true },
      { col: "sales_rep_name", kind: "text" },
      { col: "return_date", kind: "date", required: true, def: todayStr() },
      { col: "return_type", kind: "text", def: "NORMAL" },
      { col: "return_reason", kind: "text" },
      { col: "warehouse_id", kind: "warehouse" },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "sreturnLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "return_quantity", kind: "qty", required: true, def: "1" },
        { col: "unit_price", kind: "money", def: "0" },
        { col: "tax_rate", kind: "rate", def: "13" },
        { col: "return_reason", kind: "text" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "base_uom_name", label: "colUnit" },
        { col: "return_quantity", kind: "qty", label: "colReturnQty" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "tax_rate", kind: "rate", label: "colTaxRate" },
        { col: "amount", kind: "money", label: "colAmountExclTax" },
        { col: "tax_amount", kind: "money", label: "colTaxAmount" },
        { col: "return_reason", label: "colReturnReason" },
      ],
    },
    actions: [
      { name: "confirm", from: ["DRAFT"], label: "docConfirm", kind: "ok" },
      { name: "complete", from: ["CONFIRMED"], label: "docComplete", kind: "ok" },
      { name: "cancel", from: ["DRAFT", "CONFIRMED"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/sinvoice/index", api: "/api/v1/erp/so/invoices", perm: "so:invoice", pk: "invoice_id", noCol: "invoice_no",
    titleKey: "sinvoiceTitle", descKey: "sinvoiceDesc", newKey: "newSinvoice", editKey: "editSinvoice",
    statusPrefix: "sinvoice", statuses: ["DRAFT", "VERIFIED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", VERIFIED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { invoice_no: "colInvoiceNo", invoice_type: "colInvoiceType", client_id: "colClientName", invoice_date: "colInvoiceDate", amount: "colAmountExclTax", tax_amount: "colTaxAmount", total_amount: "colTotalAmount", verified_amount: "colVerifiedAmount", line_count: "colLines", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", unit: "colUnit", quantity: "colQuantity", unit_price: "colUnitPrice", tax_rate: "colTaxRate", line_amount: "colLineAmount" },
    columns: [
      { col: "invoice_no", mono: true, label: "colInvoiceNo" },
      { col: "client_name", label: "colClientName" },
      { col: "invoice_date", kind: "date", label: "colInvoiceDate" },
      { col: "amount", kind: "money", label: "colAmountExclTax" },
      { col: "tax_amount", kind: "money", label: "colTaxAmount" },
      { col: "total_amount", kind: "money", label: "colTotalAmount" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "invoice_type", kind: "text", def: "VAT" },
      { col: "client_id", kind: "client", required: true },
      { col: "invoice_date", kind: "date", required: true, def: todayStr() },
      { col: "currency", kind: "text", def: "CNY" },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "sinvoiceLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "quantity", kind: "qty", required: true, def: "1" },
        { col: "unit_price", kind: "money", def: "0" },
        { col: "tax_rate", kind: "rate", def: "13" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "unit", label: "colUnit" },
        { col: "quantity", kind: "qty", label: "colQuantity" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "tax_rate", kind: "rate", label: "colTaxRate" },
        { col: "line_amount", kind: "money", label: "colAmountExclTax" },
        { col: "tax_amount", kind: "money", label: "colTaxAmount" },
        { col: "total_amount", kind: "money", label: "colLineAmount" },
      ],
    },
    actions: [
      { name: "verify", from: ["DRAFT"], label: "docVerify", kind: "ok" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  // ==================== 信用额度 ====================
  var creditState = { page: 1, keyword: "", status: "" };
  var CREDIT_TAG = { FROZEN: "tag--warn", USED: "tag--ok", RELEASED: "tag--muted" };
  var CREDIT_SPEC = { pk: "usage_id", api: "/api/v1/erp/so/credits", titleKey: "creditTitle" };

  async function renderCredits(container) {
    var query = "?page=" + creditState.page + "&pageSize=10&keyword=" + encodeURIComponent(creditState.keyword) + "&status=" + encodeURIComponent(creditState.status);
    var body = await api("GET", "/api/v1/erp/so/credits" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && creditState.page > 1) { creditState.page = 1; return renderCredits(container); }
    var reload = function () { return renderCredits(container); };

    var rows = items.map(function (r) {
      var status = String(r.status || "");
      var frozen = status === "FROZEN";
      var base = ' data-id="' + esc(r.usage_id) + '">';
      var actions = "";
      if (frozen && can("so:credit:edit")) actions += '<button type="button" class="btn-link" data-act="edit"' + base + esc(t("edit")) + "</button>";
      if (frozen && can("so:credit:use")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="use"' + base + esc(t("docUse")) + "</button>";
      if (frozen && can("so:credit:release")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="release"' + base + esc(t("docRelease")) + "</button>";
      if (frozen && can("so:credit:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete"' + base + esc(t("delete")) + "</button>";
      return (
        "<tr>" +
        "<td>" + esc(r.client_name || ("#" + r.client_id)) + "</td>" +
        '<td class="mono">' + esc(r.so_id || "—") + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.amount)) + "</td>" +
        '<td><span class="tag ' + (CREDIT_TAG[status] || "tag--muted") + '">' + esc(tEnum("credit", status)) + "</span></td>" +
        '<td class="num">' + esc(root.formatMoney(r.frozen_amount)) + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.used_amount)) + "</td>" +
        '<td class="num">' + esc(root.formatDateTime(r.create_time)) + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");

    var statusOptions = [{ value: "", label: t("allStatus") }].concat(["FROZEN", "USED", "RELEASED"].map(function (v) { return { value: v, label: tEnum("credit", v) }; }));
    container.innerHTML =
      pageHead(t("creditTitle"), t("creditDesc"), can("so:credit:add") ? '<button type="button" class="btn btn--primary" id="crd-new-btn">' + esc(t("newCredit")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="crd-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(creditState.keyword) + '">' +
      selectHtml("crd-status", statusOptions, creditState.status) +
      '<button type="button" class="btn" id="crd-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="crd-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colClientName")) + "</th><th>" + esc(t("colSoNo")) + '</th><th class="num">' + esc(t("colCreditAmount")) + "</th><th>" + esc(t("colStatus")) + '</th><th class="num">' + esc(t("colFrozenAmount")) + '</th><th class="num">' + esc(t("colUsedAmount")) + '</th><th class="num">' + esc(t("colCreatedAt")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" + pagerHtml("crd", creditState.page, pages, total) + "</section>";

    container.querySelector("#crd-status").addEventListener("change", function (event) { creditState.status = event.target.value; creditState.page = 1; reload(); });
    var searchInput = container.querySelector("#crd-search");
    var doSearch = function () { creditState.keyword = searchInput.value.trim(); creditState.page = 1; reload(); };
    container.querySelector("#crd-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) { if (event.key === "Enter") doSearch(); });
    container.querySelector("#crd-reset-btn").addEventListener("click", function () { creditState.keyword = ""; creditState.status = ""; creditState.page = 1; reload(); });
    container.querySelector("#crd-prev").addEventListener("click", function () { if (creditState.page > 1) { creditState.page -= 1; reload(); } });
    container.querySelector("#crd-next").addEventListener("click", function () { if (creditState.page < pages) { creditState.page += 1; reload(); } });
    var newBtn = container.querySelector("#crd-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openCreditEditor(null, reload); });

    var byId = {};
    items.forEach(function (r) { byId[String(r.usage_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = byId[String(id)];
        try {
          if (act === "edit") { await openCreditEditor(row, reload); return; }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/so/credits/" + id);
            root.toast(t("deletedOk"), "success");
            await reload();
            return;
          }
          if (act === "use" || act === "release") {
            var label = t(act === "use" ? "docUse" : "docRelease");
            if (!(await root.confirm(t("docActionConfirm", { action: label }), label))) return;
            await api("POST", "/api/v1/erp/so/credits/" + id + "/actions/" + act);
            root.toast(t("docActionDone"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openCreditEditor(row, onDone) {
    var options = await fetchOptions(true);
    var isEdit = !!row;
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("colClientName"), selectHtml("crd-client", docOptions(options, "client"), isEdit ? row.client_id : ""), { required: true }) +
      fieldHtml(t("colCreditAmount"), '<input class="input input--num" id="crd-amount" inputmode="decimal" value="' + esc(isEdit ? formatQty(row.amount) : "") + '">', { required: true }) +
      fieldHtml(t("colSoNo"), '<input class="input" id="crd-so" inputmode="numeric" value="' + esc(isEdit && row.so_id ? row.so_id : "") + '">') +
      "</div>" +
      '<p class="modal-error" id="crd-error"></p>';
    root.openModal({
      title: isEdit ? t("editCredit") : t("newCredit"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "crd-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#crd-error");
            errEl.textContent = "";
            var clientId = h.body.querySelector("#crd-client").value;
            var amount = h.body.querySelector("#crd-amount").value.trim();
            var soId = h.body.querySelector("#crd-so").value.trim();
            if (!clientId || !amount || !isNumber(amount) || Number(amount) <= 0) { errEl.textContent = t("billRequired"); return; }
            var payload = { clientId: clientId, amount: amount, soId: soId };
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/so/credits/" + row.usage_id, payload);
              else await api("POST", "/api/v1/erp/so/credits", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  root.registerPage("erp/credit/index", renderCredits);

  // ==================== Day 3：生产完整版 + Wave 0 余项（引擎页） ====================
  registerDoc({
    route: "erp/prod_plan/index", api: "/api/v1/erp/prd/plans", perm: "prd:plan", pk: "plan_id", noCol: "plan_no",
    titleKey: "prodplanTitle", descKey: "prodplanDesc", newKey: "newProdplan", editKey: "editProdplan",
    statusPrefix: "prodplan", statuses: ["DRAFT", "CONFIRMED", "RELEASED", "CLOSED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", CONFIRMED: "tag--info", RELEASED: "tag--ok", CLOSED: "tag--muted", CANCELLED: "tag--muted" },
    labels: { plan_no: "colPlanNo", plan_name: "colPlanName", plan_type: "colPlanType", plan_date: "colPlanDate", start_date: "colStartDate", end_date: "colEndDate", priority: "colPriority", planner_name: "colPlannerName", total_quantity: "colTotalQuantity", remark: "colRemark" },
    columns: [
      { col: "plan_no", mono: true, label: "colPlanNo" },
      { col: "plan_name", label: "colPlanName" },
      { col: "plan_type", label: "colPlanType" },
      { col: "plan_date", kind: "date", label: "colPlanDate" },
      { col: "total_quantity", kind: "qty", label: "colTotalQuantity" },
    ],
    fields: [
      { col: "plan_name", kind: "text", required: true },
      { col: "plan_type", kind: "text", def: "MONTHLY" },
      { col: "plan_date", kind: "date", required: true, def: todayStr() },
      { col: "start_date", kind: "date" },
      { col: "end_date", kind: "date" },
      { col: "priority", kind: "number", def: "1" },
      { col: "planner_name", kind: "text" },
      { col: "total_quantity", kind: "number" },
      { col: "remark", kind: "text", full: true },
    ],
    actions: [
      { name: "confirm", from: ["DRAFT"], label: "docConfirm", kind: "ok" },
      { name: "release", from: ["CONFIRMED"], label: "docRelease", kind: "ok" },
      { name: "close", from: ["RELEASED", "CONFIRMED"], label: "docClose", kind: "warn" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/mrp/index", api: "/api/v1/erp/prd/mrps", perm: "prd:mrp", pk: "requirement_id", noCol: "requirement_no",
    titleKey: "mrpTitle", descKey: "mrpDesc", newKey: "newMrp", editKey: "editMrp",
    extraButtons: [{ id: "mrp-explode-btn", labelKey: "mrpExplode", perm: "prd:mrp:explode", onClick: function (reload) { openMrpExplode(reload); } }],
    statusPrefix: "mrp", statuses: ["DRAFT", "CONFIRMED", "ISSUED", "CLOSED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", CONFIRMED: "tag--info", ISSUED: "tag--ok", CLOSED: "tag--muted", CANCELLED: "tag--muted" },
    labels: { requirement_no: "colRequirementNo", plan_no: "colPlanNo", requirement_date: "colRequirementDate", total_material_types: "colMaterialTypes", total_required_quantity: "colTotalReqQty", line_count: "colLines", planner_name: "colPlannerName", required_quantity: "colRequiredQty", stock_quantity: "colStockQty", shortage_quantity: "colShortageQty", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", unit: "colUnit" },
    columns: [
      { col: "requirement_no", mono: true, label: "colRequirementNo" },
      { col: "plan_no", label: "colPlanNo" },
      { col: "requirement_date", kind: "date", label: "colRequirementDate" },
      { col: "total_required_quantity", kind: "qty", label: "colTotalReqQty" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "plan_no", kind: "text" },
      { col: "requirement_date", kind: "date", required: true, def: todayStr() },
      { col: "planner_name", kind: "text" },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "mrpLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "required_quantity", kind: "qty", required: true, def: "1" },
        { col: "stock_quantity", kind: "qty", def: "0" },
        { col: "shortage_quantity", kind: "qty", def: "0" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "material_spec", label: "colSpec" },
        { col: "unit", label: "colUnit" },
        { col: "required_quantity", kind: "qty", label: "colRequiredQty" },
        { col: "stock_quantity", kind: "qty", label: "colStockQty" },
        { col: "shortage_quantity", kind: "qty", label: "colShortageQty" },
        { col: "remark", label: "colRemark" },
      ],
    },
    actions: [
      { name: "confirm", from: ["DRAFT"], label: "docConfirm", kind: "ok" },
      { name: "issue", from: ["CONFIRMED"], label: "docIssue", kind: "ok" },
      { name: "close", from: ["ISSUED", "CONFIRMED"], label: "docClose", kind: "warn" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/work_report/index", api: "/api/v1/erp/prd/work-reports", perm: "prd:workreport", pk: "report_id", noCol: "report_no",
    titleKey: "workreportTitle", descKey: "workreportDesc", newKey: "newWorkreport", editKey: "editWorkreport",
    statusPrefix: "workreport", statusCol: "report_status", statuses: ["DRAFT", "AUDITED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", AUDITED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { report_no: "colReportNo", wo_no: "colWoNo", wo_name: "colWoName", process_name: "colProcessName", worker_name: "colWorkerName", report_date: "colReportDate", reported_qty: "colReportedQty", good_qty: "colGoodQty", scrap_qty: "colScrapQty", remark: "colRemark" },
    columns: [
      { col: "report_no", mono: true, label: "colReportNo" },
      { col: "wo_no", label: "colWoNo" },
      { col: "process_name", label: "colProcessName" },
      { col: "worker_name", label: "colWorkerName" },
      { col: "reported_qty", kind: "qty", label: "colReportedQty" },
      { col: "good_qty", kind: "qty", label: "colGoodQty" },
      { col: "report_date", kind: "date", label: "colReportDate" },
    ],
    fields: [
      { col: "wo_no", kind: "text" },
      { col: "wo_name", kind: "text" },
      { col: "process_name", kind: "text" },
      { col: "worker_name", kind: "text" },
      { col: "report_date", kind: "date", required: true, def: todayStr() },
      { col: "reported_qty", kind: "number", required: true, def: "0" },
      { col: "good_qty", kind: "number", def: "0" },
      { col: "scrap_qty", kind: "number", def: "0" },
      { col: "remark", kind: "text", full: true },
    ],
    actions: [
      { name: "audit", from: ["DRAFT"], label: "docAudit", kind: "ok" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/prd_issue/index", api: "/api/v1/erp/wm/prd-issues", perm: "wm:prdissue", pk: "issue_id", noCol: "issue_code",
    titleKey: "prdissueTitle", descKey: "prdissueDesc", newKey: "newPrdissue", editKey: "editPrdissue",
    statusPrefix: "prdissue", statuses: ["DRAFT", "CONFIRMED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", CONFIRMED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { issue_code: "colPrdIssueNo", wo_no: "colWoNo", warehouse_id: "colWarehouse", issue_date: "colIssueDate", line_count: "colLines", issuer_name: "colIssuer", material_code: "colMaterialCode", material_name: "colMaterialName", material_spec: "colSpec", base_uom_name: "colUnit", quantity: "colQuantity", unit_price: "colUnitPrice", amount: "colLineAmount" },
    columns: [
      { col: "issue_code", mono: true, label: "colPrdIssueNo" },
      { col: "wo_no", label: "colWoNo" },
      { col: "warehouse_name", label: "colWarehouse" },
      { col: "issue_date", kind: "date", label: "colIssueDate" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    fields: [
      { col: "wo_no", kind: "text" },
      { col: "warehouse_id", kind: "warehouse", required: true },
      { col: "issuer_name", kind: "text" },
      { col: "issue_date", kind: "date", required: true, def: todayStr() },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "docLines",
      fields: [
        { col: "material_id", kind: "material", required: true },
        { col: "quantity", kind: "qty", required: true, def: "1" },
        { col: "unit_price", kind: "money", def: "0" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "material_spec", label: "colSpec" },
        { col: "base_uom_name", label: "colUnit" },
        { col: "quantity", kind: "qty", label: "colQuantity" },
        { col: "unit_price", kind: "money", label: "colUnitPrice" },
        { col: "amount", kind: "money", label: "colLineAmount" },
        { col: "remark", label: "colRemark" },
      ],
    },
    actions: [
      { name: "confirm", from: ["DRAFT"], label: "docConfirm", kind: "ok" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/subcontract/index", api: "/api/v1/erp/prd/subcontracts", perm: "prd:subcontract", pk: "subcontract_id", noCol: "subcontract_no",
    titleKey: "subcontractTitle", descKey: "subcontractDesc", newKey: "newSubcontract", editKey: "editSubcontract",
    statusPrefix: "subcontract", statuses: ["DRAFT", "RELEASED", "IN_PROGRESS", "COMPLETED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", RELEASED: "tag--info", IN_PROGRESS: "tag--warn", COMPLETED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { subcontract_no: "colSubcontractNo", vendor_id: "colVendor", material_id: "colMaterialName", planned_qty: "colPlannedQty", actual_qty: "colActualQty", unit_price: "colUnitPrice", plan_start_date: "colPlanStart", plan_end_date: "colPlanEnd", wo_no: "colWoNo", remark: "colRemark" },
    columns: [
      { col: "subcontract_no", mono: true, label: "colSubcontractNo" },
      { col: "vendor_name", label: "colVendor" },
      { col: "material_name", label: "colMaterialName" },
      { col: "planned_qty", kind: "qty", label: "colPlannedQty" },
      { col: "unit_price", kind: "money", label: "colUnitPrice" },
      { col: "plan_start_date", kind: "date", label: "colPlanStart" },
      { col: "plan_end_date", kind: "date", label: "colPlanEnd" },
    ],
    fields: [
      { col: "vendor_id", kind: "vendor", required: true },
      { col: "material_id", kind: "material", required: true },
      { col: "planned_qty", kind: "number", required: true, def: "0" },
      { col: "unit_price", kind: "number", def: "0" },
      { col: "plan_start_date", kind: "date" },
      { col: "plan_end_date", kind: "date" },
      { col: "wo_no", kind: "text" },
      { col: "remark", kind: "text", full: true },
    ],
    actions: [
      { name: "release", from: ["DRAFT"], label: "docRelease", kind: "ok" },
      { name: "start", from: ["RELEASED"], label: "docStart", kind: "ok" },
      { name: "complete", from: ["IN_PROGRESS"], label: "docComplete", kind: "ok" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });

  registerDoc({
    route: "erp/bom/index", api: "/api/v1/erp/prd/boms", perm: "prd:bom", pk: "bom_id",
    titleKey: "bomTitle", descKey: "bomDesc", newKey: "newBom", editKey: "editBom",
    labels: { bom_name: "colBomName", bom_version: "colBomVersion", bom_type: "colBomType", source_type: "colType", parent_material_id: "colParentMaterial", effective_date: "colEffectiveDate", expiry_date: "colExpiryDate", material_code: "colMaterialCode", material_name: "colMaterialName", child_material_id: "colChildMaterial", quantity_per_parent: "colQtyPerParent", loss_rate: "colLossRate", line_count: "colLines", is_current: "bomIsCurrent", remark: "colRemark" },
    columns: [
      { col: "bom_name", label: "colBomName" },
      { col: "material_code", label: "colMaterialCode" },
      { col: "material_name", label: "colMaterialName" },
      { col: "bom_version", label: "colBomVersion" },
      { col: "bom_type", label: "colBomType" },
      { col: "is_current", kind: "flag", label: "bomIsCurrent" },
      { col: "line_count", kind: "qty", label: "colLines" },
    ],
    rowActions: [
      { name: "activate", labelKey: "bomActivate", perm: "prd:bom:activate", kind: "ok", when: function (r) { return String(r.is_current) !== "1"; }, onClick: async function (row, reload) {
        if (!(await root.confirm(t("docActionConfirm", { action: t("bomActivate") }), t("bomActivate")))) return;
        await api("POST", "/api/v1/erp/prd/boms/" + row.bom_id + "/activate");
        root.toast(t("docActionDone"), "success");
        await reload();
      } },
      { name: "alternatives", labelKey: "bomAlternatives", perm: "prd:bom:alternate", onClick: function (row) { return openBomAlternatives(row); } },
    ],
    fields: [
      { col: "bom_name", kind: "text", required: true },
      { col: "parent_material_id", kind: "material", required: true, show: "material_name" },
      { col: "bom_version", kind: "text", def: "V1.0", required: true },
      { col: "bom_type", kind: "text", def: "PRODUCTION", required: true },
      { col: "source_type", kind: "text", def: "SELF", required: true, label: "colType" },
      { col: "effective_date", kind: "date" },
      { col: "expiry_date", kind: "date" },
      { col: "remark", kind: "text", full: true },
    ],
    lines: {
      labelKey: "bomLines",
      fields: [
        { col: "child_material_id", kind: "material", required: true },
        { col: "quantity_per_parent", kind: "qty", required: true, def: "1" },
        { col: "loss_rate", kind: "rate", def: "0" },
        { col: "source_type", kind: "text", def: "SELF", required: true, label: "colType" },
        { col: "remark", kind: "text" },
      ],
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "quantity_per_parent", kind: "qty", label: "colQtyPerParent" },
        { col: "loss_rate", kind: "rate", label: "colLossRate" },
        { col: "remark", label: "colRemark" },
      ],
    },
  });

  registerDoc({
    route: "erp/dept/index", api: "/api/v1/system/depts", perm: "system:dept", pk: "dept_id",
    titleKey: "deptTitle", descKey: "deptDesc", newKey: "newDept", editKey: "editDept",
    labels: { dept_name: "colDeptName", parent_id: "colParentId", dept_category: "colDeptCategory", order_num: "colOrderNum", phone: "colPhone", email: "colEmail", dept_code: "colDeptCode", dept_type: "colDeptType", status: "colStatus" },
    columns: [
      { col: "dept_name", label: "colDeptName" },
      { col: "parent_id", kind: "qty", label: "colParentId" },
      { col: "dept_code", mono: true, label: "colDeptCode" },
      { col: "dept_category", label: "colDeptCategory" },
      { col: "order_num", kind: "qty", label: "colOrderNum" },
      { col: "phone", label: "colPhone" },
    ],
    fields: [
      { col: "dept_name", kind: "text", required: true },
      { col: "parent_id", kind: "number", def: "0" },
      { col: "dept_category", kind: "text" },
      { col: "order_num", kind: "number", def: "0" },
      { col: "phone", kind: "text" },
      { col: "email", kind: "text" },
      { col: "dept_code", kind: "text" },
      { col: "dept_type", kind: "text" },
      { col: "status", kind: "text", def: "0" },
    ],
  });

  registerDoc({
    route: "erp/tenant/index", api: "/api/v1/system/tenants", perm: "system:tenant", pk: "id",
    titleKey: "tenantTitle", descKey: "tenantDesc", newKey: "newTenant", editKey: "editTenant",
    labels: { tenant_id: "colTenantId", company_name: "colCompanyName", contact_user_name: "colContactUser", contact_phone: "colContactPhone", license_number: "colLicenseNumber", address: "colAddress", domain: "colDomain", expire_time: "colExpireTime", intro: "colIntro", status: "colStatus" },
    columns: [
      { col: "tenant_id", mono: true, label: "colTenantId" },
      { col: "company_name", label: "colCompanyName" },
      { col: "contact_user_name", label: "colContactUser" },
      { col: "contact_phone", label: "colContactPhone" },
      { col: "expire_time", kind: "date", label: "colExpireTime" },
    ],
    fields: [
      { col: "tenant_id", kind: "text", required: true },
      { col: "company_name", kind: "text", required: true },
      { col: "contact_user_name", kind: "text" },
      { col: "contact_phone", kind: "text" },
      { col: "license_number", kind: "text" },
      { col: "address", kind: "text" },
      { col: "domain", kind: "text" },
      { col: "expire_time", kind: "date" },
      { col: "intro", kind: "text", full: true },
      { col: "status", kind: "text", def: "0" },
      { col: "remark", kind: "text", full: true },
    ],
  });

  // ==================== 生产退料（专用页：单行快捷新建 + 确认入库） ====================
  var prtState = { page: 1, keyword: "", status: "" };

  async function renderPrdReturns(container) {
    var query = "?page=" + prtState.page + "&pageSize=10&keyword=" + encodeURIComponent(prtState.keyword) + "&status=" + encodeURIComponent(prtState.status);
    var body = await api("GET", "/api/v1/erp/wm/prd-returns" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && prtState.page > 1) { prtState.page = 1; return renderPrdReturns(container); }
    var reload = function () { return renderPrdReturns(container); };

    var rows = items.map(function (r) {
      var status = String(r.status || "");
      var draft = status === "DRAFT";
      var base = ' data-id="' + esc(r.return_id) + '">';
      var actions = '<button type="button" class="btn-link" data-act="detail"' + base + esc(t("detail")) + "</button>";
      if (draft && can("wm:prdreturn:confirm")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="confirm"' + base + esc(t("docConfirm")) + "</button>";
      if (draft && can("wm:prdreturn:cancel")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="cancel"' + base + esc(t("docCancel")) + "</button>";
      if (draft && can("wm:prdreturn:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete"' + base + esc(t("delete")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.return_no) + "</td>" +
        "<td>" + esc(r.warehouse_name || "—") + "</td>" +
        "<td>" + esc(r.source_doc || "—") + "</td>" +
        '<td class="num">' + esc(root.formatDate(r.return_date)) + "</td>" +
        '<td class="num">' + esc(r.line_count === null || r.line_count === undefined ? 0 : r.line_count) + "</td>" +
        '<td><span class="tag ' + (draft ? "tag--muted" : status === "CONFIRMED" ? "tag--ok" : "tag--muted") + '">' + esc(tEnum("prdreturn", status)) + "</span></td>" +
        '<td class="actions-cell">' + actions + "</td></tr>"
      );
    }).join("");

    var statusOptions = [{ value: "", label: t("allStatus") }].concat(["DRAFT", "CONFIRMED", "CANCELLED"].map(function (v) { return { value: v, label: tEnum("prdreturn", v) }; }));
    container.innerHTML =
      pageHead(t("prdreturnTitle"), t("prdreturnDesc"), can("wm:prdreturn:add") ? '<button type="button" class="btn btn--primary" id="prt-new-btn">' + esc(t("newPrdreturn")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="prt-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(prtState.keyword) + '">' +
      selectHtml("prt-status", statusOptions, prtState.status) +
      '<button type="button" class="btn" id="prt-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="prt-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colPrdReturnNo")) + "</th><th>" + esc(t("colWarehouse")) + "</th><th>" + esc(t("colSourceDoc")) + '</th><th class="num">' + esc(t("colReturnDate")) + '</th><th class="num">' + esc(t("colLines")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" + pagerHtml("prt", prtState.page, pages, total) + "</section>";

    container.querySelector("#prt-status").addEventListener("change", function (event) { prtState.status = event.target.value; prtState.page = 1; reload(); });
    var searchInput = container.querySelector("#prt-search");
    var doSearch = function () { prtState.keyword = searchInput.value.trim(); prtState.page = 1; reload(); };
    container.querySelector("#prt-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) { if (event.key === "Enter") doSearch(); });
    container.querySelector("#prt-reset-btn").addEventListener("click", function () { prtState.keyword = ""; prtState.status = ""; prtState.page = 1; reload(); });
    container.querySelector("#prt-prev").addEventListener("click", function () { if (prtState.page > 1) { prtState.page -= 1; reload(); } });
    container.querySelector("#prt-next").addEventListener("click", function () { if (prtState.page < pages) { prtState.page += 1; reload(); } });
    var newBtn = container.querySelector("#prt-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openPrdReturnEditor(reload); });

    var byId = {};
    items.forEach(function (r) { byId[String(r.return_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        try {
          if (act === "detail") { await openDocDetail(Object.assign({}, PRD_RETURN_DETAIL, { noCol: "return_no" }), id); return; }
          if (act === "confirm") {
            if (!(await root.confirm(t("docActionConfirm", { action: t("docConfirm") }), t("docConfirm")))) return;
            await api("POST", "/api/v1/erp/wm/prd-returns/" + id + "/actions/confirm");
            root.toast(t("docActionDone"), "success");
            await reload();
            return;
          }
          if (act === "cancel") {
            if (!(await root.confirm(t("docActionConfirm", { action: t("docCancel") }), t("docCancel"), true))) return;
            await api("POST", "/api/v1/erp/wm/prd-returns/" + id + "/actions/cancel");
            root.toast(t("docActionDone"), "success");
            await reload();
            return;
          }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/prd-returns/" + id);
            root.toast(t("deletedOk"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  var PRD_RETURN_DETAIL = {
    api: "/api/v1/erp/wm/prd-returns", pk: "return_id", titleKey: "prdreturnTitle",
    fields: [
      { col: "warehouse_name", kind: "text", label: "colWarehouse", show: "warehouse_name" },
      { col: "return_type", kind: "text", label: "colReturnType", show: "return_type" },
      { col: "source_doc", kind: "text", label: "colSourceDoc", show: "source_doc" },
      { col: "return_date", kind: "date", label: "colReturnDate", show: "return_date" },
      { col: "status", kind: "text", label: "colStatus", show: "status" },
      { col: "remark", kind: "text", label: "colRemark", show: "remark" },
    ],
    lines: {
      labelKey: "sreturnLines",
      cols: [
        { col: "material_code", label: "colMaterialCode" },
        { col: "material_name", label: "colMaterialName" },
        { col: "material_spec", label: "colSpec" },
        { col: "base_uom_name", label: "colUnit" },
        { col: "quantity", kind: "qty", label: "colQuantity" },
        { col: "remark", label: "colRemark" },
      ],
    },
  };

  async function openPrdReturnEditor(onDone) {
    var options = await fetchOptions(true);
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("colWarehouse"), selectHtml("prt-wh", docOptions(options, "warehouse"), ""), { required: true }) +
      fieldHtml(t("colSourceDoc"), '<input class="input" id="prt-source" placeholder="WO...">') +
      fieldHtml(t("colReturnDate"), '<input class="input" type="date" id="prt-date" value="' + todayStr() + '">', { required: true }) +
      fieldHtml(t("colMaterialName"), selectHtml("prt-material", docOptions(options, "material"), ""), { required: true }) +
      fieldHtml(t("colQuantity"), '<input class="input input--num" id="prt-qty" inputmode="decimal" value="1">', { required: true }) +
      fieldHtml(t("colRemark"), '<input class="input" id="prt-remark">', { full: true }) +
      "</div>" +
      '<p class="modal-error" id="prt-error"></p>';
    root.openModal({
      title: t("newPrdreturn"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "prt-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#prt-error");
            errEl.textContent = "";
            var wh = h.body.querySelector("#prt-wh").value;
            var material = h.body.querySelector("#prt-material").value;
            var qty = h.body.querySelector("#prt-qty").value.trim();
            if (!wh || !material || !qty || !isNumber(qty) || Number(qty) <= 0) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/prd-returns", {
                warehouseId: wh,
                sourceDoc: h.body.querySelector("#prt-source").value.trim(),
                returnDate: h.body.querySelector("#prt-date").value,
                remark: h.body.querySelector("#prt-remark").value.trim(),
                lines: [{ materialId: material, quantity: qty }],
              });
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  // ==================== 岗位 / 通知公告 / 文件存储（小型专用页） ====================
  function miniListHandler(container, reload, items, apiBase, editor, deleteLabel) {
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var row = items.filter(function (x) { return String(x[editor.pk]) === String(id); })[0];
        try {
          if (act === "edit") { await editor.open(row, reload); return; }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", apiBase + "/" + id);
            root.toast(t("deletedOk"), "success");
            await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function renderPosts(container) {
    var body = await api("GET", "/api/v1/system/posts?page=1&pageSize=100&keyword=" + encodeURIComponent(postState.keyword));
    var items = (body.data && body.data.items) || [];
    var total = Number((body.data || {}).total) || 0;
    var reload = function () { return renderPosts(container); };
    var rows = items.map(function (r) {
      var base = ' data-id="' + esc(r.post_id) + '">';
      var actions = "";
      if (can("system:post:edit")) actions += '<button type="button" class="btn-link" data-act="edit"' + base + esc(t("edit")) + "</button>";
      if (can("system:post:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete"' + base + esc(t("delete")) + "</button>";
      return "<tr><td class=\"mono\">" + esc(r.post_code) + "</td><td>" + esc(r.post_name) + '</td><td class="num">' + esc(r.post_sort) + "</td><td>" + esc(r.remark || "—") + '</td><td class="actions-cell">' + (actions || "—") + "</td></tr>";
    }).join("");
    container.innerHTML =
      pageHead(t("postTitle"), t("postDesc"), can("system:post:add") ? '<button type="button" class="btn btn--primary" id="post-new-btn">' + esc(t("newPost")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group"><input class="input input--search" id="post-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(postState.keyword) + '"><button type="button" class="btn" id="post-search-btn">' + esc(t("search")) + "</button></div><span class=\"panel-note\">" + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colPostCode")) + "</th><th>" + esc(t("colPostName")) + '</th><th class="num">' + esc(t("colPostSort")) + "</th><th>" + esc(t("colRemark")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="5" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div></section>";
    var newBtn = container.querySelector("#post-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { postEditor.open(null, reload); });
    var input = container.querySelector("#post-search");
    var go = function () { postState.keyword = input.value.trim(); reload(); };
    container.querySelector("#post-search-btn").addEventListener("click", go);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") go(); });
    miniListHandler(container, reload, items, "/api/v1/system/posts", postEditor);
  }

  var postEditor = {
    pk: "post_id",
    open: function (row, onDone) {
      var isEdit = !!row;
      root.openModal({
        title: isEdit ? t("editPost") : t("newPost"),
        body:
          '<div class="form-grid">' +
          fieldHtml(t("colPostCode"), '<input class="input" id="post-code" value="' + esc(isEdit ? row.post_code : "") + '">', { required: true }) +
          fieldHtml(t("colPostName"), '<input class="input" id="post-name" value="' + esc(isEdit ? row.post_name : "") + '">', { required: true }) +
          fieldHtml(t("colPostSort"), '<input class="input input--num" id="post-sort" inputmode="numeric" value="' + esc(isEdit ? row.post_sort : "0") + '">') +
          fieldHtml(t("colRemark"), '<input class="input" id="post-remark" value="' + esc(isEdit ? row.remark || "" : "") + '">', { full: true }) +
          '</div><p class="modal-error" id="post-error"></p>',
        footer: [
          { label: t("cancel"), onClick: function (h) { h.close(); } },
          {
            label: t("save"), kind: "primary", id: "post-save",
            onClick: async function (h, btn) {
              var errEl = h.body.querySelector("#post-error");
              errEl.textContent = "";
              var payload = {
                postCode: h.body.querySelector("#post-code").value.trim(),
                postName: h.body.querySelector("#post-name").value.trim(),
                postSort: h.body.querySelector("#post-sort").value.trim() || "0",
                remark: h.body.querySelector("#post-remark").value.trim(),
              };
              if (!payload.postCode || !payload.postName) { errEl.textContent = t("billRequired"); return; }
              btn.disabled = true;
              try {
                if (isEdit) await api("PUT", "/api/v1/system/posts/" + row.post_id, payload);
                else await api("POST", "/api/v1/system/posts", payload);
                root.toast(t("savedOk"), "success");
                h.close();
                await onDone();
              } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
            },
          },
        ],
      });
    },
  };
  var postState = { keyword: "" };

  async function renderNotices(container) {
    var body = await api("GET", "/api/v1/system/notices?page=1&pageSize=50&keyword=" + encodeURIComponent(noticeState.keyword));
    var items = (body.data && body.data.items) || [];
    var total = Number((body.data || {}).total) || 0;
    var reload = function () { return renderNotices(container); };
    var rows = items.map(function (r) {
      var base = ' data-id="' + esc(r.notice_id) + '">';
      var actions = "";
      if (can("system:notice:edit")) actions += '<button type="button" class="btn-link" data-act="edit"' + base + esc(t("edit")) + "</button>";
      if (can("system:notice:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete"' + base + esc(t("delete")) + "</button>";
      return "<tr><td>" + esc(r.notice_title) + "</td><td>" + esc(r.notice_type || "—") + "</td><td>" + esc(String(r.notice_content || "").slice(0, 40)) + (String(r.notice_content || "").length > 40 ? "…" : "") + '</td><td class="num">' + esc(root.formatDateTime(r.create_time)) + '</td><td class="actions-cell">' + (actions || "—") + "</td></tr>";
    }).join("");
    container.innerHTML =
      pageHead(t("noticeTitle"), t("noticeDesc"), can("system:notice:add") ? '<button type="button" class="btn btn--primary" id="notice-new-btn">' + esc(t("newNotice")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group"><input class="input input--search" id="notice-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(noticeState.keyword) + '"><button type="button" class="btn" id="notice-search-btn">' + esc(t("search")) + "</button></div><span class=\"panel-note\">" + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colNoticeTitle")) + "</th><th>" + esc(t("colNoticeType")) + "</th><th>" + esc(t("colNoticeContent")) + '</th><th class="num">' + esc(t("colCreatedAt")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="5" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div></section>";
    var newBtn = container.querySelector("#notice-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { noticeEditor.open(null, reload); });
    var input = container.querySelector("#notice-search");
    var go = function () { noticeState.keyword = input.value.trim(); reload(); };
    container.querySelector("#notice-search-btn").addEventListener("click", go);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") go(); });
    miniListHandler(container, reload, items, "/api/v1/system/notices", noticeEditor);
  }

  var noticeEditor = {
    pk: "notice_id",
    open: function (row, onDone) {
      var isEdit = !!row;
      root.openModal({
        title: isEdit ? t("editNotice") : t("newNotice"),
        size: "lg",
        body:
          '<div class="form-grid">' +
          fieldHtml(t("colNoticeTitle"), '<input class="input" id="nt-title" value="' + esc(isEdit ? row.notice_title : "") + '">', { required: true }) +
          fieldHtml(t("colNoticeType"), selectHtml("nt-type", [{ value: "1", label: "1" }, { value: "2", label: "2" }], isEdit ? row.notice_type || "1" : "1")) +
          fieldHtml(t("colNoticeContent"), '<textarea class="input" id="nt-content" rows="4">' + esc(isEdit ? row.notice_content || "" : "") + "</textarea>", { full: true }) +
          fieldHtml(t("colRemark"), '<input class="input" id="nt-remark" value="' + esc(isEdit ? row.remark || "" : "") + '">', { full: true }) +
          '</div><p class="modal-error" id="nt-error"></p>',
        footer: [
          { label: t("cancel"), onClick: function (h) { h.close(); } },
          {
            label: t("save"), kind: "primary", id: "nt-save",
            onClick: async function (h, btn) {
              var errEl = h.body.querySelector("#nt-error");
              errEl.textContent = "";
              var payload = {
                noticeTitle: h.body.querySelector("#nt-title").value.trim(),
                noticeType: h.body.querySelector("#nt-type").value,
                noticeContent: h.body.querySelector("#nt-content").value,
                remark: h.body.querySelector("#nt-remark").value.trim(),
              };
              if (!payload.noticeTitle) { errEl.textContent = t("billRequired"); return; }
              btn.disabled = true;
              try {
                if (isEdit) await api("PUT", "/api/v1/system/notices/" + row.notice_id, payload);
                else await api("POST", "/api/v1/system/notices", payload);
                root.toast(t("savedOk"), "success");
                h.close();
                await onDone();
              } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
            },
          },
        ],
      });
    },
  };
  var noticeState = { keyword: "" };

  async function renderOss(container) {
    var body = await api("GET", "/api/v1/system/oss-files?page=1&pageSize=50&keyword=" + encodeURIComponent(ossState.keyword));
    var items = (body.data && body.data.items) || [];
    var total = Number((body.data || {}).total) || 0;
    var reload = function () { return renderOss(container); };
    var rows = items.map(function (r) {
      var actions = "";
      if (r.service === "local" && r.url && String(r.url).indexOf("/download/") >= 0) {
        actions += '<button type="button" class="btn-link" data-act="download" data-url="' + esc(r.url) + '" data-name="' + esc(r.original_name || "download.bin") + '">' + esc(t("ossDownload")) + "</button>";
      }
      if (can("system:oss:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(r.oss_id) + '">' + esc(t("delete")) + "</button>";
      return "<tr><td>" + esc(r.file_name) + "</td><td>" + esc(r.original_name) + "</td><td>" + esc(r.service || "—") + '</td><td class="mono">' + esc(r.url || "—") + '</td><td class="num">' + esc(root.formatDateTime(r.create_time)) + '</td><td class="actions-cell">' + (actions || "—") + "</td></tr>";
    }).join("");
    var ossActions = "";
    if (can("system:oss:add")) {
      ossActions += '<input type="file" id="oss-upload-input" class="input" style="max-width:220px" aria-label="' + esc(t("ossUpload")) + '">' +
        '<button type="button" class="btn btn--primary" id="oss-upload-btn">' + esc(t("ossUpload")) + "</button>" +
        '<button type="button" class="btn" id="oss-new-btn">' + esc(t("newOss")) + "</button>";
    }
    container.innerHTML =
      pageHead(t("ossTitle"), t("ossDesc"), ossActions) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group"><input class="input input--search" id="oss-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(ossState.keyword) + '"><button type="button" class="btn" id="oss-search-btn">' + esc(t("search")) + "</button></div><span class=\"panel-note\">" + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colFileName")) + "</th><th>" + esc(t("colOriginalName")) + "</th><th>" + esc(t("colService")) + "</th><th>" + esc(t("colUrl")) + '</th><th class="num">' + esc(t("colCreatedAt")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="6" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div></section>";
    var newBtn = container.querySelector("#oss-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { ossEditor.open(reload); });
    var uploadBtn = container.querySelector("#oss-upload-btn");
    if (uploadBtn) uploadBtn.addEventListener("click", async function () {
      var fileInput = container.querySelector("#oss-upload-input");
      var file = fileInput && fileInput.files && fileInput.files[0];
      if (!file) { root.toast(t("ossChooseFile"), "error"); return; }
      try {
        var token = root.getToken ? root.getToken() : "";
        var uploadUrl = root.apiBase + "/api/v1/system/oss-files/upload?fileName=" + encodeURIComponent(file.name) +
          "&originalName=" + encodeURIComponent(file.name) + "&lang=" + encodeURIComponent(i18n.current());
        var uploadRes = await fetch(uploadUrl, {
          method: "POST",
          headers: { Authorization: "Bearer " + token, "Content-Type": "application/octet-stream" },
          body: await file.arrayBuffer(),
        });
        var uploadBody = await uploadRes.json().catch(function () { return null; });
        if (!uploadRes.ok || (uploadBody && uploadBody.ok === false)) {
          throw new Error((uploadBody && (uploadBody.error || uploadBody.msg)) || ("HTTP " + uploadRes.status));
        }
        root.toast(t("savedOk"), "success");
        await reload();
      } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    });
    Array.prototype.forEach.call(container.querySelectorAll('[data-act="download"]'), function (button) {
      button.addEventListener("click", async function () {
        try {
          var token = root.getToken ? root.getToken() : "";
          var downloadRes = await fetch(root.apiBase + button.getAttribute("data-url"), { headers: { Authorization: "Bearer " + token } });
          if (!downloadRes.ok) throw new Error("HTTP " + downloadRes.status);
          var blob = await downloadRes.blob();
          var link = document.createElement("a");
          link.href = URL.createObjectURL(blob);
          link.download = button.getAttribute("data-name") || "download.bin";
          document.body.appendChild(link);
          link.click();
          setTimeout(function () { URL.revokeObjectURL(link.href); if (link.parentNode) link.parentNode.removeChild(link); }, 1000);
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
    var input = container.querySelector("#oss-search");
    var go = function () { ossState.keyword = input.value.trim(); reload(); };
    container.querySelector("#oss-search-btn").addEventListener("click", go);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") go(); });
    miniListHandler(container, reload, items, "/api/v1/system/oss-files", { pk: "oss_id", open: function () {} });
  }

  var ossEditor = {
    pk: "oss_id",
    open: function (onDone) {
      root.openModal({
        title: t("newOss"),
        body:
          '<div class="form-grid">' +
          fieldHtml(t("colFileName"), '<input class="input" id="oss-fname" placeholder="2026/12/a.png">', { required: true }) +
          fieldHtml(t("colOriginalName"), '<input class="input" id="oss-orig" placeholder="a.png">', { required: true }) +
          fieldHtml(t("colFileSuffix"), '<input class="input" id="oss-suffix" placeholder="png">') +
          fieldHtml(t("colUrl"), '<input class="input" id="oss-url" placeholder="/profile/oss/a.png">') +
          fieldHtml(t("colService"), '<input class="input" id="oss-service" value="local">') +
          '</div><p class="modal-error" id="oss-error"></p>',
        footer: [
          { label: t("cancel"), onClick: function (h) { h.close(); } },
          {
            label: t("save"), kind: "primary", id: "oss-save",
            onClick: async function (h, btn) {
              var errEl = h.body.querySelector("#oss-error");
              errEl.textContent = "";
              var payload = {
                fileName: h.body.querySelector("#oss-fname").value.trim(),
                originalName: h.body.querySelector("#oss-orig").value.trim(),
                fileSuffix: h.body.querySelector("#oss-suffix").value.trim(),
                url: h.body.querySelector("#oss-url").value.trim(),
                service: h.body.querySelector("#oss-service").value.trim() || "local",
              };
              if (!payload.fileName || !payload.originalName) { errEl.textContent = t("billRequired"); return; }
              btn.disabled = true;
              try {
                await api("POST", "/api/v1/system/oss-files", payload);
                root.toast(t("savedOk"), "success");
                h.close();
                await onDone();
              } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
            },
          },
        ],
      });
    },
  };
  var ossState = { keyword: "" };

  root.registerPage("erp/prd_return/index", renderPrdReturns);
  root.registerPage("erp/post/index", renderPosts);
  root.registerPage("erp/notice/index", renderNotices);
  root.registerPage("erp/oss/index", renderOss);

  // ==================== Day 4：财务深化（汇率 / 固定资产 / 期间关账 / 账龄分析 / 现金流量表） ====================
  registerDoc({
    route: "erp/fin_rate/index", api: "/api/v1/erp/fin/currency-rates", perm: "fin:rate", pk: "rate_id",
    titleKey: "rateTitle", descKey: "rateDesc", newKey: "newRate", editKey: "editRate",
    labels: { currency: "colCurrency", base_currency: "colBaseCurrency", rate_date: "colRateDate", rate: "colRate", rate_type: "colRateType" },
    columns: [
      { col: "currency", mono: true, label: "colCurrency" },
      { col: "base_currency", mono: true, label: "colBaseCurrency" },
      { col: "rate_date", kind: "date", label: "colRateDate" },
      { col: "rate", kind: "qty", label: "colRate" },
      { col: "rate_type", label: "colRateType" },
    ],
    fields: [
      { col: "currency", kind: "text", required: true, def: "USD" },
      { col: "base_currency", kind: "text", def: "CNY" },
      { col: "rate_date", kind: "date", required: true, def: todayStr() },
      { col: "rate", kind: "number", required: true, def: "7.1" },
      { col: "rate_type", kind: "text", def: "SPOT" },
    ],
  });

  registerDoc({
    route: "erp/fin_asset/index", api: "/api/v1/erp/fin/assets", perm: "fin:asset", pk: "asset_id",
    titleKey: "assetTitle", descKey: "assetDesc", newKey: "newAsset", editKey: "editAsset",
    statusPrefix: "asset", statuses: ["IN_USE", "DISPOSED"], editable: ["IN_USE"], filterable: true,
    tag: { IN_USE: "tag--ok", DISPOSED: "tag--muted" },
    labels: { asset_no: "colAssetNo", asset_name: "colAssetName", category_id: "colCategoryId", original_value: "colOriginalValue", salvage_value: "colSalvageValue", useful_life: "colUsefulLife", depreciation_method: "colDepreciationMethod", acquisition_date: "colAcquisitionDate", in_use_date: "colInUseDate", location: "colLocation", cumulative_depreciation: "colCumulativeDepreciation", net_book_value: "colNetBookValue", status: "colStatus" },
    columns: [
      { col: "asset_no", mono: true, label: "colAssetNo" },
      { col: "asset_name", label: "colAssetName" },
      { col: "original_value", kind: "money", label: "colOriginalValue" },
      { col: "cumulative_depreciation", kind: "money", label: "colCumulativeDepreciation" },
      { col: "net_book_value", kind: "money", label: "colNetBookValue" },
      { col: "acquisition_date", kind: "date", label: "colAcquisitionDate" },
    ],
    fields: [
      { col: "asset_no", kind: "text", required: true },
      { col: "asset_name", kind: "text", required: true },
      { col: "category_id", kind: "number", required: true, def: "0" },
      { col: "original_value", kind: "number", required: true, def: "0" },
      { col: "salvage_value", kind: "number", def: "0" },
      { col: "useful_life", kind: "number", required: true, def: "10" },
      { col: "depreciation_method", kind: "text", def: "STRAIGHT_LINE" },
      { col: "acquisition_date", kind: "date", required: true, def: todayStr() },
      { col: "in_use_date", kind: "date" },
      { col: "location", kind: "text" },
      { col: "cumulative_depreciation", kind: "number", required: true, def: "0" },
      { col: "net_book_value", kind: "number", required: true, def: "0" },
      { col: "status", kind: "text", required: true, def: "IN_USE" },
    ],
    actions: [
      { name: "dispose", from: ["IN_USE"], label: "docDispose", kind: "warn" },
    ],
  });

  // ==================== 期间关账 ====================
  async function renderPeriods(container) {
    var body = await api("GET", "/api/v1/erp/fin/period-closes");
    var items = (body.data && body.data.items) || [];
    var reload = function () { return renderPeriods(container); };
    var rows = items.map(function (r) {
      var status = String(r.status || "");
      var closed = status === "CLOSED";
      var actions = "";
      if (!closed && can("fin:period:close")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="close" data-id="' + esc(r.period_id) + '">' + esc(t("docClose")) + "</button>";
      if (closed && can("fin:period:open")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="open" data-id="' + esc(r.period_id) + '">' + esc(t("docReopen")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.fiscal_year) + "-" + esc(String(r.period_no).padStart(2, "0")) + "</td>" +
        "<td>" + esc(r.period_name || "—") + "</td>" +
        '<td class="num">' + esc(root.formatDate(r.start_date)) + " ~ " + esc(root.formatDate(r.end_date)) + "</td>" +
        '<td><span class="tag ' + (closed ? "tag--info" : "tag--ok") + '">' + esc(tEnum("period", status)) + "</span></td>" +
        '<td class="num">' + esc(r.voucher_count === null || r.voucher_count === undefined ? 0 : r.voucher_count) + "</td>" +
        '<td class="num">' + esc(r.draft_count === null || r.draft_count === undefined ? 0 : r.draft_count) + "</td>" +
        '<td class="num">' + esc(r.closed_time ? root.formatDateTime(r.closed_time) : "—") + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");
    container.innerHTML =
      pageHead(t("periodTitle"), t("periodDesc"), "") +
      '<section class="panel"><div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colFiscalYear")) + "</th><th>" + esc(t("colPeriodName")) + '</th><th class="num">' + esc(t("colPeriodRange")) + "</th><th>" + esc(t("colStatus")) + '</th><th class="num">' + esc(t("colVoucherCount")) + '</th><th class="num">' + esc(t("colDraftCount")) + '</th><th class="num">' + esc(t("colClosedTime")) + "</th><th>" + esc(t("actions")) + "</th>" +
      "</tr></thead><tbody>" + (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div></section>";
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var act = button.getAttribute("data-act");
        var id = button.getAttribute("data-id");
        var label = t(act === "close" ? "docClose" : "docReopen");
        try {
          if (!(await root.confirm(t("docActionConfirm", { action: label }), label, true))) return;
          await api("POST", "/api/v1/erp/fin/periods/" + id + "/actions/" + act);
          root.toast(t("docActionDone"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  root.registerPage("erp/fin_period/index", renderPeriods);

  // ==================== 账龄分析 ====================
  var agingState = { type: "ar", asOf: todayStr() };

  async function renderAging(container) {
    var body = await api("GET", "/api/v1/erp/fin/aging?type=" + encodeURIComponent(agingState.type) + "&asOf=" + encodeURIComponent(agingState.asOf));
    var data = body.data || {};
    var rows = Array.isArray(data.rows) ? data.rows : [];
    var buckets = data.buckets || {};
    var keys = ["0-30", "31-60", "61-90", "90+"];
    var bucketCards = keys.map(function (k) {
      return '<div class="detail-item"><span class="detail-label">' + esc(k) + ' ' + esc(t("colDays")) + '</span><span class="detail-value num">' + esc(root.formatMoney(buckets[k] || 0)) + "</span></div>";
    }).join("") + '<div class="detail-item"><span class="detail-label">' + esc(t("totalRow")) + '</span><span class="detail-value num">' + esc(root.formatMoney(buckets.total || 0)) + "</span></div>";
    var trs = rows.map(function (r) {
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.doc_no || "—") + "</td>" +
        "<td>" + esc(r.partner || "—") + "</td>" +
        '<td class="num">' + esc(root.formatDate(r.doc_date)) + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.original_amount !== undefined ? r.original_amount : r.amount)) + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.settled_amount || 0)) + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.amount)) + "</td>" +
        '<td class="num">' + esc(r.days) + "</td>" +
        '<td><span class="tag tag--muted">' + esc(r.bucket) + "</span></td></tr>"
      );
    }).join("");
    container.innerHTML =
      pageHead(t("agingTitle"), t("agingDesc"), "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      selectHtml("aging-type", [{ value: "ar", label: t("agingTypeAR") }, { value: "ap", label: t("agingTypeAP") }], agingState.type) +
      '<input class="input" type="date" id="aging-asof" value="' + esc(agingState.asOf) + '">' +
      '<button type="button" class="btn btn--primary" id="aging-load">' + esc(t("search")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: rows.length })) + "</span></div>" +
      '<div class="detail-grid" id="aging-buckets">' + bucketCards + "</div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colDocNo")) + "</th><th>" + esc(t("colPartner")) + '</th><th class="num">' + esc(t("colDocDate")) + '</th><th class="num">' + esc(t("colOriginalAmount")) + '</th><th class="num">' + esc(t("colSettledAmount")) + '</th><th class="num">' + esc(t("colOutstanding")) + '</th><th class="num">' + esc(t("colDays")) + "</th><th>" + esc(t("colBucket")) + "</th></tr></thead><tbody>" +
      (trs || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div></section>";
    var reload = function () { return renderAging(container); };
    container.querySelector("#aging-type").addEventListener("change", function (e) { agingState.type = e.target.value; reload(); });
    container.querySelector("#aging-load").addEventListener("click", function () { agingState.asOf = container.querySelector("#aging-asof").value || todayStr(); reload(); });
  }
  root.registerPage("erp/fin_aging/index", renderAging);

  // ==================== 现金流量表（可按会计期间筛选） ====================
  var cashState = { periodId: "" };
  async function renderCashflow(container) {
    var periodBody = await api("GET", "/api/v1/erp/fin/period-closes");
    var periods = (periodBody.data && periodBody.data.items) || [];
    var query = cashState.periodId ? "?periodId=" + encodeURIComponent(cashState.periodId) : "";
    var body = await api("GET", "/api/v1/erp/fin/cash-flow" + query);
    var data = body.data || {};
    var cats = Array.isArray(data.categories) ? data.categories : [];
    var totals = data.totals || {};
    var labelOf = function (c) { return c === "OPERATING" ? t("cashOp") : c === "INVESTING" ? t("cashInv") : c === "FINANCING" ? t("cashFin") : c; };
    var trs = cats.map(function (r) {
      return (
        "<tr><td>" + esc(labelOf(r.category)) + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.inflow)) + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.outflow)) + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.net)) + "</td>" +
        '<td class="num">' + esc(r.voucher_count) + "</td></tr>"
      );
    }).join("");
    trs += '<tr style="font-weight:600"><td>' + esc(t("totalRow")) + '</td><td class="num">' + esc(root.formatMoney(totals.inflow || 0)) + '</td><td class="num">' + esc(root.formatMoney(totals.outflow || 0)) + '</td><td class="num">' + esc(root.formatMoney(totals.net || 0)) + '</td><td class="num" id="cash-total-vouchers">' + esc(cats.reduce(function (acc, r) { return acc + Number(r.voucher_count || 0); }, 0)) + "</td></tr>";
    var periodOptions = [{ value: "", label: t("allPeriods") }].concat(periods.map(function (p) {
      return { value: String(p.period_id), label: p.fiscal_year + "-" + String(p.period_no).padStart(2, "0") + (p.period_name ? " · " + p.period_name : "") };
    }));
    container.innerHTML =
      pageHead(t("cashflowTitle"), t("cashflowDesc"), "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<label class="field-label" for="cash-period">' + esc(t("colPeriod")) + "</label>" +
      selectHtml("cash-period", periodOptions, cashState.periodId) +
      '</div><span class="panel-note" id="cash-period-note">' + esc(data.period ? (data.period.fiscal_year + "-" + String(data.period.period_no).padStart(2, "0")) : t("allPeriods")) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colCategory")) + '</th><th class="num">' + esc(t("colInflow")) + '</th><th class="num">' + esc(t("colOutflow")) + '</th><th class="num">' + esc(t("colNetFlow")) + '</th><th class="num">' + esc(t("colVouchers")) + "</th></tr></thead><tbody>" + trs + "</tbody></table></div></section>";
    container.querySelector("#cash-period").addEventListener("change", function (e) { cashState.periodId = e.target.value; renderCashflow(container); });
  }
  root.registerPage("erp/fin_cashflow/index", renderCashflow);

  // ==================== Day 5：排程计划 / MES 派工 ====================
  registerDoc({
    route: "erp/schedule_plan/index", api: "/api/v1/erp/prd/schedule-plans", perm: "prd:schedule", pk: "plan_id", noCol: "plan_no",
    titleKey: "scheduleTitle", descKey: "scheduleDesc", newKey: "newSchedule", editKey: "editSchedule",
    statusPrefix: "schedule", statuses: ["DRAFT", "CONFIRMED", "RELEASED", "CANCELLED"], editable: ["DRAFT"], filterable: true,
    tag: { DRAFT: "tag--muted", CONFIRMED: "tag--info", RELEASED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { plan_no: "colPlanNo", plan_name: "colPlanName", workshop_name: "colWorkshopName", start_date: "colStartDate", horizon_days: "colHorizonDays", strategy: "colStrategy", wo_count: "colWoCount", task_count: "colTaskCount", total_hours: "colTotalHours", remark: "colRemark" },
    columns: [
      { col: "plan_no", mono: true, label: "colPlanNo" },
      { col: "plan_name", label: "colPlanName" },
      { col: "workshop_name", label: "colWorkshopName" },
      { col: "start_date", kind: "date", label: "colStartDate" },
      { col: "task_count", kind: "qty", label: "colTaskCount" },
      { col: "total_hours", kind: "qty", label: "colTotalHours" },
    ],
    fields: [
      { col: "plan_name", kind: "text", required: true },
      { col: "workshop_name", kind: "text" },
      { col: "start_date", kind: "date", required: true, def: todayStr() },
      { col: "horizon_days", kind: "number", def: "7" },
      { col: "strategy", kind: "text", def: "ORDER_DATE" },
      { col: "wo_count", kind: "number", def: "0" },
      { col: "task_count", kind: "number", def: "0" },
      { col: "total_hours", kind: "number", def: "0" },
      { col: "remark", kind: "text", full: true },
    ],
    actions: [
      { name: "confirm", from: ["DRAFT"], label: "docConfirm", kind: "ok" },
      { name: "solve", from: ["DRAFT"], label: "docSolve", kind: "ok" },
      { name: "release", from: ["CONFIRMED"], label: "docRelease", kind: "ok" },
      { name: "cancel", from: ["DRAFT"], label: "docCancel", kind: "warn" },
    ],
  });
  registerDoc({
    route: "erp/mes_dispatch/index", api: "/api/v1/erp/mes/dispatches", perm: "mes:dispatch", pk: "dispatch_id", noCol: "dispatch_no",
    titleKey: "dispatchTitle", descKey: "dispatchDesc", newKey: "newDispatch", editKey: "editDispatch",
    statusPrefix: "dispatch", statusCol: "dispatch_status", statuses: ["PENDING", "IN_PROGRESS", "COMPLETED", "CANCELLED"], editable: ["PENDING"], filterable: true,
    tag: { PENDING: "tag--muted", IN_PROGRESS: "tag--warn", COMPLETED: "tag--ok", CANCELLED: "tag--muted" },
    labels: { dispatch_no: "colDispatchNo", mes_wo_id: "colMesWoId", process_id: "colProcessId", wo_no: "colWoNo", process_code: "colProcessCode", process_name: "colProcessName", workcenter_code: "colWorkcenterCode", operator_name: "colOperatorName", planned_qty: "colPlannedQty", good_qty: "colGoodQty", scrap_qty: "colScrapQty", actual_start_time: "colActualStart", actual_end_time: "colActualEnd", remark: "colRemark" },
    columns: [
      { col: "dispatch_no", mono: true, label: "colDispatchNo" },
      { col: "wo_no", label: "colWoNo" },
      { col: "process_name", label: "colProcessName" },
      { col: "workcenter_code", label: "colWorkcenterCode" },
      { col: "operator_name", label: "colOperatorName" },
      { col: "planned_qty", kind: "qty", label: "colPlannedQty" },
      { col: "good_qty", kind: "qty", label: "colGoodQty" },
    ],
    fields: [
      { col: "mes_wo_id", kind: "number", required: true, def: "0" },
      { col: "process_id", kind: "number", required: true, def: "0" },
      { col: "wo_no", kind: "text" },
      { col: "process_code", kind: "text" },
      { col: "process_name", kind: "text" },
      { col: "workcenter_code", kind: "text" },
      { col: "operator_name", kind: "text" },
      { col: "planned_qty", kind: "number", required: true, def: "1" },
      { col: "good_qty", kind: "number", def: "0" },
      { col: "scrap_qty", kind: "number", def: "0" },
      { col: "remark", kind: "text", full: true },
    ],
    actions: [
      { name: "start", from: ["PENDING"], label: "docStart", kind: "ok" },
      { name: "complete", from: ["IN_PROGRESS"], label: "docComplete", kind: "ok" },
      { name: "cancel", from: ["PENDING"], label: "docCancel", kind: "warn" },
    ],
  });

  // ==================== 报表中心（SQL 数据集报表：运行 + CSV 导出） ====================
  var rptState = { page: 1, keyword: "" };
  async function renderReports(container) {
    var body = await api("GET", "/api/v1/erp/rpt/definitions?page=" + rptState.page + "&pageSize=10&keyword=" + encodeURIComponent(rptState.keyword));
    var data = body.data || {}; var items = Array.isArray(data.items) ? data.items : []; var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    var reload = function () { return renderReports(container); };
    var rows = items.map(function (r) {
      var base = ' data-id="' + esc(r.report_id) + '">';
      var actions = '<button type="button" class="btn-link btn-link--ok" data-act="run"' + base + esc(t("rptRun")) + "</button>";
      if (can("rpt:def:edit")) actions += '<button type="button" class="btn-link" data-act="edit"' + base + esc(t("edit")) + "</button>";
      if (can("rpt:def:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete"' + base + esc(t("delete")) + "</button>";
      return "<tr><td class=\"mono\">" + esc(r.code) + "</td><td>" + esc(r.name) + "</td><td>" + esc(r.kind || "SQL") + "</td><td>" + esc(root.formatDateTime(r.create_time)) + '</td><td class="actions-cell">' + actions + "</td></tr>";
    }).join("");
    container.innerHTML = pageHead(t("rptTitle"), t("rptDesc"), can("rpt:def:add") ? '<button type="button" class="btn btn--primary" id="rpt-new-btn">' + esc(t("newRpt")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group"><input class="input input--search" id="rpt-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(rptState.keyword) + '"><button type="button" class="btn" id="rpt-search-btn">' + esc(t("search")) + "</button></div><span class=\"panel-note\">" + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colRptCode")) + "</th><th>" + esc(t("colRptName")) + "</th><th>" + esc(t("colRptKind")) + "</th><th>" + esc(t("colCreatedAt")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="5" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" + pagerHtml("rpt", rptState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#rpt-new-btn"); if (newBtn) newBtn.addEventListener("click", function () { openRptEditor(null, reload); });
    var input = container.querySelector("#rpt-search");
    var go = function () { rptState.keyword = input.value.trim(); rptState.page = 1; reload(); };
    container.querySelector("#rpt-search-btn").addEventListener("click", go);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") go(); });
    container.querySelector("#rpt-prev").addEventListener("click", function () { if (rptState.page > 1) { rptState.page -= 1; reload(); } });
    container.querySelector("#rpt-next").addEventListener("click", function () { if (rptState.page < pages) { rptState.page += 1; reload(); } });
    var byId = {}; items.forEach(function (r) { byId[String(r.report_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id"); var act = button.getAttribute("data-act"); var row = byId[String(id)];
        try {
          if (act === "run") { await openRptResult(id, row); return; }
          if (act === "edit") { openRptEditor(row, reload); return; }
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/rpt/definitions/" + id);
            root.toast(t("deletedOk"), "success"); await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  function openRptEditor(row, onDone) {
    var isEdit = !!row;
    root.openModal({
      title: isEdit ? t("editRpt") : t("newRpt"), size: "lg",
      body: '<div class="form-grid">' +
        fieldHtml(t("colRptCode"), '<input class="input" id="rpt-code" value="' + esc(isEdit ? row.code : "") + '" placeholder="INVOICE_LIST">', { required: true }) +
        fieldHtml(t("colRptName"), '<input class="input" id="rpt-name" value="' + esc(isEdit ? row.name : "") + '">', { required: true }) +
        fieldHtml(t("colRptKind"), '<input class="input" id="rpt-kind" value="' + esc(isEdit ? row.kind || "SQL" : "SQL") + '">') +
        fieldHtml(t("colRptSql"), '<textarea class="input" id="rpt-sql" rows="5" placeholder="SELECT ...">' + esc(isEdit ? row.draft_json || "" : "") + "</textarea>", { full: true, required: true }) +
        '</div><p class="modal-error" id="rpt-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        { label: t("save"), kind: "primary", id: "rpt-save", onClick: async function (h, btn) {
          var errEl = h.body.querySelector("#rpt-error"); errEl.textContent = "";
          var payload = { code: h.body.querySelector("#rpt-code").value.trim(), name: h.body.querySelector("#rpt-name").value.trim(), kind: h.body.querySelector("#rpt-kind").value.trim() || "SQL", draftJson: h.body.querySelector("#rpt-sql").value.trim() };
          if (!payload.code || !payload.name || !payload.draftJson) { errEl.textContent = t("billRequired"); return; }
          btn.disabled = true;
          try {
            if (isEdit) await api("PUT", "/api/v1/erp/rpt/definitions/" + row.report_id, payload);
            else await api("POST", "/api/v1/erp/rpt/definitions", payload);
            root.toast(t("savedOk"), "success"); h.close(); await onDone();
          } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
        } },
      ],
    });
  }
  async function openRptResult(reportId, row) {
    var res = await api("GET", "/api/v1/erp/rpt/definitions/" + reportId + "/run");
    var data = res.data || {}; var cols = data.columns || []; var rows = data.rows || [];
    var html = '<div id="rpt-result">';
    if (!rows.length) html += '<p class="empty">' + esc(t("noData")) + "</p>";
    else {
      html += '<div class="table-wrap"><table><thead><tr>' + cols.map(function (c) { return "<th>" + esc(c) + "</th>"; }).join("") + "</tr></thead><tbody>" +
        rows.map(function (r) { return "<tr>" + cols.map(function (c) { var v = r[c]; return "<td>" + esc(v === null || v === undefined ? "" : String(v)) + "</td>"; }).join("") + "</tr>"; }).join("") + "</tbody></table></div>";
    }
    html += '</div><p class="modal-error" id="rpt-run-error"></p>';
    root.openModal({
      title: t("rptRunTitle") + " · " + (row && row.name ? row.name : ""), size: "xl", body: html,
      footer: [
        { label: t("rptExportExcel"), id: "rpt-export-excel", onClick: async function (h, btn) {
          btn.disabled = true;
          try {
            var xlsRes = await api("GET", "/api/v1/erp/rpt/definitions/" + reportId + "/run?format=excel");
            var xml = (xlsRes.data && xlsRes.data.excel) || "";
            var blob = new Blob([xml], { type: "application/vnd.ms-excel;charset=utf-8" });
            var url = URL.createObjectURL(blob);
            var a = document.createElement("a"); a.href = url; a.download = ((row && row.code) || "report") + ".xls"; document.body.appendChild(a); a.click(); document.body.removeChild(a);
            URL.revokeObjectURL(url);
            root.toast(t("rptExported"), "success");
          } catch (error) { h.body.querySelector("#rpt-run-error").textContent = error.message; } finally { btn.disabled = false; }
        } },
        { label: t("rptExport"), id: "rpt-export", onClick: async function (h, btn) {
          btn.disabled = true;
          try {
            var csvRes = await api("GET", "/api/v1/erp/rpt/definitions/" + reportId + "/run?format=csv");
            var csv = (csvRes.data && csvRes.data.csv) || "";
            var blob = new Blob(["\ufeff" + csv], { type: "text/csv;charset=utf-8" });
            var url = URL.createObjectURL(blob);
            var a = document.createElement("a"); a.href = url; a.download = ((row && row.code) || "report") + ".csv"; document.body.appendChild(a); a.click(); document.body.removeChild(a);
            URL.revokeObjectURL(url);
            root.toast(t("rptExported"), "success");
          } catch (error) { h.body.querySelector("#rpt-run-error").textContent = error.message; } finally { btn.disabled = false; }
        } },
        { label: t("close"), onClick: function (h) { h.close(); } },
      ],
    });
  }
  root.registerPage("erp/report/index", renderReports);

  // ==================== Day 7：MES 质量检验 / 设备台账 / IoT 设备 / AI 知识库 / 站内消息 / 支付订单 ====================
  registerDoc({
    route: "erp/qc/index", api: "/api/v1/erp/qc/iqcs", perm: "qc:iqc", pk: "iqc_id", noCol: "iqc_no",
    titleKey: "qcTitle", descKey: "qcDesc", newKey: "newQc", editKey: "editQc",
    statusPrefix: "iqc", statuses: ["PENDING", "PASS", "FAIL"], editable: ["PENDING"], filterable: true,
    tag: { PENDING: "tag--muted", PASS: "tag--ok", FAIL: "tag--danger" },
    labels: { iqc_no: "colIqcNo", material_id: "colMaterialName", material_name: "colMaterialName", material_code: "colMaterialCode", vendor_id: "colVendor", vendor_name: "colVendor", quantity: "colQuantity", sample_qty: "colSampleQty", defect_qty: "colDefectQty", inspect_result: "colInspectResult", inspector_name: "colInspector", inspect_time: "colInspectTime", remark: "colRemark" },
    columns: [
      { col: "iqc_no", mono: true, label: "colIqcNo" },
      { col: "material_name", label: "colMaterialName" },
      { col: "quantity", kind: "qty", label: "colQuantity" },
      { col: "sample_qty", kind: "qty", label: "colSampleQty" },
      { col: "defect_qty", kind: "qty", label: "colDefectQty" },
      { col: "inspect_result", label: "colInspectResult" },
      { col: "inspector_name", label: "colInspector" },
      { col: "inspect_time", kind: "date", label: "colInspectTime" },
    ],
    fields: [
      { col: "material_id", kind: "material", required: true },
      { col: "vendor_id", kind: "vendor" },
      { col: "quantity", kind: "number", required: true, def: "1" },
      { col: "sample_qty", kind: "number", def: "1" },
      { col: "defect_qty", kind: "number", def: "0" },
      { col: "inspect_result", kind: "text", def: "PASS" },
      { col: "inspector_name", kind: "text" },
      { col: "inspect_time", kind: "date", required: true, def: todayStr() },
      { col: "remark", kind: "text", full: true },
    ],
    actions: [
      { name: "pass", from: ["PENDING"], label: "qcPass", kind: "ok" },
      { name: "fail", from: ["PENDING"], label: "qcFail", kind: "danger" },
    ],
  });

  registerDoc({
    route: "erp/equipment/index", api: "/api/v1/erp/eq/equipments", perm: "eq:equipment", pk: "equipment_id",
    titleKey: "eqTitle", descKey: "eqDesc", newKey: "newEq", editKey: "editEq",
    statusPrefix: "eqstatus", statuses: ["ACTIVE", "IDLE"], editable: [], filterable: false,
    tag: { ACTIVE: "tag--ok", IDLE: "tag--muted" },
    labels: { equipment_code: "colEqCode", equipment_name: "colEqName", equipment_type: "colEqType", model: "colModel", manufacturer: "colManufacturer", location: "colLocation", workcenter_code: "colWorkcenter", purchase_date: "colPurchaseDate", warranty_date: "colWarrantyDate", status: "colStatus", remark: "colRemark" },
    columns: [
      { col: "equipment_code", mono: true, label: "colEqCode" },
      { col: "equipment_name", label: "colEqName" },
      { col: "equipment_type", label: "colEqType" },
      { col: "model", label: "colModel" },
      { col: "manufacturer", label: "colManufacturer" },
      { col: "location", label: "colLocation" },
      { col: "workcenter_code", label: "colWorkcenter" },
    ],
    fields: [
      { col: "equipment_code", kind: "text", required: true },
      { col: "equipment_name", kind: "text", required: true },
      { col: "equipment_type", kind: "text" },
      { col: "model", kind: "text" },
      { col: "manufacturer", kind: "text" },
      { col: "location", kind: "text" },
      { col: "workcenter_code", kind: "text" },
      { col: "purchase_date", kind: "date" },
      { col: "warranty_date", kind: "date" },
    ],
  });

  registerDoc({
    route: "erp/iot_device/index", api: "/api/v1/erp/iot/devices", perm: "iot:device", pk: "device_id",
    titleKey: "iotTitle", descKey: "iotDesc", newKey: "newIot", editKey: "editIot",
    labels: { device_code: "colDeviceCode", device_name: "colDeviceName", product_id: "colProductId", product_name: "colProductName", protocol_type: "colProtocolType", connection_status: "colConnStatus", ip_address: "colIp", firmware_version: "colFirmware", location: "colLocation", remark: "colRemark" },
    columns: [
      { col: "device_code", mono: true, label: "colDeviceCode" },
      { col: "device_name", label: "colDeviceName" },
      { col: "product_name", label: "colProductName" },
      { col: "protocol_type", label: "colProtocolType" },
      { col: "connection_status", label: "colConnStatus" },
      { col: "ip_address", mono: true, label: "colIp" },
    ],
    fields: [
      { col: "device_code", kind: "text", required: true },
      { col: "device_name", kind: "text", required: true },
      { col: "product_id", kind: "number", required: true, def: "0" },
      { col: "product_name", kind: "text" },
      { col: "protocol_type", kind: "text", def: "MQTT" },
      { col: "connection_status", kind: "text", def: "OFFLINE" },
      { col: "ip_address", kind: "text" },
      { col: "firmware_version", kind: "text" },
      { col: "location", kind: "text" },
      { col: "remark", kind: "text", full: true },
    ],
  });

  registerDoc({
    route: "erp/ai_doc/index", api: "/api/v1/erp/ai/knowledge-docs", perm: "ai:doc", pk: "id",
    titleKey: "aiTitle", descKey: "aiDesc", newKey: "newAi", editKey: "editAi",
    labels: { knowledge_id: "colKnowledgeId", file_name: "colFileName", file_path: "colFilePath", file_size: "colFileSize", chunk_count: "colChunkCount", status: "colStatus", error_message: "colErrorMsg" },
    columns: [
      { col: "knowledge_id", kind: "qty", label: "colKnowledgeId" },
      { col: "file_name", label: "colFileName" },
      { col: "file_path", mono: true, label: "colFilePath" },
      { col: "file_size", kind: "qty", label: "colFileSize" },
      { col: "chunk_count", kind: "qty", label: "colChunkCount" },
    ],
    fields: [
      { col: "knowledge_id", kind: "number", required: true, def: "0" },
      { col: "file_name", kind: "text", required: true },
      { col: "file_path", kind: "text" },
      { col: "file_size", kind: "number", def: "0" },
      { col: "chunk_count", kind: "number", def: "0" },
      { col: "error_message", kind: "text", full: true },
    ],
  });

  registerDoc({
    route: "erp/im_message/index", api: "/api/v1/erp/im/messages", perm: "im:message", pk: "message_id",
    titleKey: "imTitle", descKey: "imDesc", newKey: "newIm", editKey: "editIm",
    labels: { from_user_id: "colFromUser", to_user_id: "colToUser", content: "colContent", msg_type: "colMsgType", is_read: "colIsRead" },
    columns: [
      { col: "from_user_id", kind: "qty", label: "colFromUser" },
      { col: "to_user_id", kind: "qty", label: "colToUser" },
      { col: "msg_type", label: "colMsgType" },
      { col: "content", label: "colContent" },
      { col: "is_read", label: "colIsRead" },
    ],
    fields: [
      { col: "from_user_id", kind: "number", required: true, def: "1" },
      { col: "to_user_id", kind: "number" },
      { col: "content", kind: "text", required: true, full: true },
      { col: "msg_type", kind: "text", def: "TEXT" },
      { col: "is_read", kind: "text", def: "N" },
    ],
  });

  registerDoc({
    route: "erp/pay_order/index", api: "/api/v1/erp/pay/orders", perm: "pay:order", pk: "order_id", noCol: "order_number",
    titleKey: "payTitle", descKey: "payDesc", newKey: "newPay", editKey: "editPay",
    statusCol: "order_status", statusPrefix: "pay", statuses: ["UNPAID", "PAID", "REFUNDED", "CANCELLED"], editable: ["UNPAID"], filterable: true,
    extraButtons: [{ id: "pay-summary-btn", labelKey: "paySummary", perm: "pay:order:list", onClick: function () { openPaySummary(); } }],
    tag: { UNPAID: "tag--warn", PAID: "tag--ok", REFUNDED: "tag--warn", CANCELLED: "tag--muted" },
    labels: { order_number: "colOrderNumber", third_number: "colThirdNumber", order_status: "colOrderStatus", biz_type: "colBizType", biz_id: "colBizId", client_id: "colClientName", total_amount: "colTotalAmount", actual_amount: "colActualAmount", order_content: "colOrderContent", pay_type: "colPayType", pay_time: "colPayTime" },
    columns: [
      { col: "order_number", mono: true, label: "colOrderNumber" },
      { col: "biz_type", label: "colBizType" },
      { col: "total_amount", kind: "money", label: "colTotalAmount" },
      { col: "actual_amount", kind: "money", label: "colActualAmount" },
      { col: "pay_type", label: "colPayType" },
      { col: "pay_time", kind: "date", label: "colPayTime" },
    ],
    fields: [
      { col: "biz_type", kind: "text", def: "ORDER" },
      { col: "biz_id", kind: "number" },
      { col: "client_id", kind: "number" },
      { col: "total_amount", kind: "number", required: true, def: "0" },
      { col: "actual_amount", kind: "number", def: "0" },
      { col: "order_content", kind: "text", full: true },
      { col: "pay_type", kind: "text", def: "MOCK" },
    ],
    actions: [
      { name: "pay", from: ["UNPAID"], label: "docPay", kind: "ok" },
      { name: "refund", from: ["PAID"], label: "payRefund", kind: "warn" },
      { name: "cancel", from: ["UNPAID"], label: "docCancel", kind: "warn" },
    ],
  });

  // ==================== 工作流中心（流程定义 + 审批任务） ====================
  var wfFlows = [];
  var wfTasks = [];
  async function renderWorkflow(container) {
    var fRes = await api("GET", "/api/v1/erp/wf/flows?page=1&pageSize=20&keyword=");
    var tRes = await api("GET", "/api/v1/erp/wf/tasks?page=1&pageSize=10&keyword=");
    wfFlows = (fRes.data && fRes.data.items) || [];
    wfTasks = (tRes.data && tRes.data.items) || [];
    var reload = function () { return renderWorkflow(container); };
    var flowRows = wfFlows.map(function (f) {
      var actions = "";
      if (can("wf:flow:edit")) actions += '<button type="button" class="btn-link" data-wf-act="flow-edit" data-id="' + esc(f.id) + '">' + esc(t("edit")) + "</button>";
      if (can("wf:flow:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-wf-act="flow-delete" data-id="' + esc(f.id) + '">' + esc(t("delete")) + "</button>";
      return "<tr><td class=\"mono\">" + esc(f.model_id) + "</td><td class=\"mono\">" + esc(f.node_key) + "</td><td>" + esc(f.node_name || "—") + "</td><td>" + esc(f.form_key || "—") + "</td><td>" + esc(f.app_type || "—") + '</td><td class="actions-cell">' + (actions || "—") + "</td></tr>";
    }).join("");
    var taskRows = wfTasks.map(function (tk) {
      var status = String(tk.act_status || "");
      var base = ' data-id="' + esc(tk.id) + '">';
      var actions = "";
      if (status === "PENDING" && can("wf:task:approve")) actions += '<button type="button" class="btn-link btn-link--ok" data-wf-act="task-approve"' + base + esc(t("wfApprove")) + "</button>";
      if (status === "PENDING" && can("wf:task:reject")) actions += '<button type="button" class="btn-link btn-link--danger" data-wf-act="task-reject"' + base + esc(t("wfReject")) + "</button>";
      if (can("wf:task:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-wf-act="task-delete"' + base + esc(t("delete")) + "</button>";
      return "<tr><td>" + esc(tk.title) + '</td><td class="mono">' + esc(tk.process_definition_key || "—") + "</td><td>" + esc(tk.proposer || "—") + "</td><td>" + esc(tk.data_id || "—") + '</td><td><span class="tag ' + (status === "APPROVED" ? "tag--ok" : status === "REJECTED" ? "tag--danger" : "tag--warn") + '">' + esc(tEnum("task", status)) + '</span></td><td class="actions-cell">' + (actions || "—") + "</td></tr>";
    }).join("");
    container.innerHTML =
      pageHead(t("wfTitle"), t("wfDesc"), "") +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">' + esc(t("wfFlowSection")) + '</h2>' + (can("wf:flow:add") ? '<button type="button" class="btn btn--sm btn--primary" id="wf-new-flow">' + esc(t("wfNewFlow")) + "</button>" : "") + "</div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("wfFlowKey")) + "</th><th>" + esc(t("wfNodeKey")) + "</th><th>" + esc(t("wfNodeName")) + "</th><th>" + esc(t("wfFormKey")) + "</th><th>" + esc(t("wfAppType")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (flowRows || '<tr><td colspan="6" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div></section>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">' + esc(t("wfTaskSection")) + '</h2>' + (can("wf:task:add") ? '<button type="button" class="btn btn--sm btn--primary" id="wf-new-task">' + esc(t("wfNewTask")) + "</button>" : "") + "</div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("wfTitleCol")) + "</th><th>" + esc(t("wfFlowKey")) + "</th><th>" + esc(t("wfProposer")) + "</th><th>" + esc(t("wfDataId")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (taskRows || '<tr><td colspan="6" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div></section>";

    var newFlow = container.querySelector("#wf-new-flow"); if (newFlow) newFlow.addEventListener("click", function () { openWfFlowEditor(null, reload); });
    var newTask = container.querySelector("#wf-new-task"); if (newTask) newTask.addEventListener("click", function () { openWfTaskEditor(reload); });
    Array.prototype.forEach.call(container.querySelectorAll("[data-wf-act]"), function (button) {
      button.addEventListener("click", async function () {
        var act = button.getAttribute("data-wf-act"); var id = button.getAttribute("data-id");
        try {
          if (act === "flow-edit") { var f = wfFlows.filter(function (x) { return String(x.id) === String(id); })[0]; openWfFlowEditor(f, reload); return; }
          if (act === "flow-delete") { if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return; await api("DELETE", "/api/v1/erp/wf/flows/" + id); root.toast(t("deletedOk"), "success"); await reload(); return; }
          if (act === "task-delete") { if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return; await api("DELETE", "/api/v1/erp/wf/tasks/" + id); root.toast(t("deletedOk"), "success"); await reload(); return; }
          if (act === "task-approve" || act === "task-reject") {
            var action = act === "task-approve" ? "approve" : "reject";
            var label = t(act === "task-approve" ? "wfApprove" : "wfReject");
            if (!(await root.confirm(t("docActionConfirm", { action: label }), label, action === "reject"))) return;
            await api("POST", "/api/v1/erp/wf/tasks/" + id + "/actions/" + action);
            root.toast(t("docActionDone"), "success"); await reload();
          }
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  function openWfFlowEditor(row, onDone) {
    var isEdit = !!row;
    root.openModal({
      title: isEdit ? t("wfEditFlow") : t("wfNewFlow"),
      body: '<div class="form-grid">' +
        fieldHtml(t("wfFlowKey"), '<input class="input" id="wff-model" value="' + esc(isEdit ? row.model_id : "") + '" placeholder="PU_ORDER">', { required: true }) +
        fieldHtml(t("wfNodeKey"), '<input class="input" id="wff-node" value="' + esc(isEdit ? row.node_key : "") + '" placeholder="APPROVE_1">', { required: true }) +
        fieldHtml(t("wfNodeName"), '<input class="input" id="wff-node-name" value="' + esc(isEdit ? row.node_name || "" : "") + '">') +
        fieldHtml(t("wfFormKey"), '<input class="input" id="wff-form" value="' + esc(isEdit ? row.form_key || "" : "") + '">') +
        fieldHtml(t("wfAppType"), '<input class="input" id="wff-app" value="' + esc(isEdit ? row.app_type || "" : "ERP") + '">') +
        '</div><p class="modal-error" id="wff-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        { label: t("save"), kind: "primary", id: "wff-save", onClick: async function (h, btn) {
          var errEl = h.body.querySelector("#wff-error"); errEl.textContent = "";
          var payload = { modelId: h.body.querySelector("#wff-model").value.trim(), nodeKey: h.body.querySelector("#wff-node").value.trim(), nodeName: h.body.querySelector("#wff-node-name").value.trim(), formKey: h.body.querySelector("#wff-form").value.trim(), appType: h.body.querySelector("#wff-app").value.trim() };
          if (!payload.modelId || !payload.nodeKey) { errEl.textContent = t("billRequired"); return; }
          btn.disabled = true;
          try {
            if (isEdit) await api("PUT", "/api/v1/erp/wf/flows/" + row.id, payload); else await api("POST", "/api/v1/erp/wf/flows", payload);
            root.toast(t("savedOk"), "success"); h.close(); await onDone();
          } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
        } },
      ],
    });
  }
  function openWfTaskEditor(onDone) {
    root.openModal({
      title: t("wfNewTask"),
      body: '<div class="form-grid">' +
        fieldHtml(t("wfTitleCol"), '<input class="input" id="wft-title" placeholder="' + esc(t("wfTitleCol")) + '">', { required: true, full: true }) +
        fieldHtml(t("wfFlowKey"), '<input class="input" id="wft-flow" value="GENERAL">') +
        fieldHtml(t("wfProposer"), '<input class="input" id="wft-proposer" value="admin">') +
        fieldHtml(t("wfDataId"), '<input class="input" id="wft-data" placeholder="PO-001">') +
        '</div><p class="modal-error" id="wft-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        { label: t("save"), kind: "primary", id: "wft-save", onClick: async function (h, btn) {
          var errEl = h.body.querySelector("#wft-error"); errEl.textContent = "";
          var payload = { title: h.body.querySelector("#wft-title").value.trim(), processDefinitionKey: h.body.querySelector("#wft-flow").value.trim() || "GENERAL", proposer: h.body.querySelector("#wft-proposer").value.trim(), dataId: h.body.querySelector("#wft-data").value.trim() };
          if (!payload.title) { errEl.textContent = t("billRequired"); return; }
          btn.disabled = true;
          try { await api("POST", "/api/v1/erp/wf/tasks", payload); root.toast(t("savedOk"), "success"); h.close(); await onDone(); } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
        } },
      ],
    });
  }
  root.registerPage("erp/workflow/index", renderWorkflow);

  // ==================== 成本核算（库存移动加权成本 + 生产领料成本） ====================
  async function renderCost(container) {
    var body = await api("GET", "/api/v1/erp/cost/summary");
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var rows = items.map(function (r) {
      return "<tr><td class=\"mono\">" + esc(r.material_code || "—") + "</td><td>" + esc(r.material_name || "—") + '</td><td class="num">' + esc(formatQty(r.quantity)) + '</td><td class="num">' + esc(root.formatMoney(r.amount)) + '</td><td class="num">' + esc(r.avg_cost || "—") + "</td></tr>";
    }).join("");
    container.innerHTML =
      pageHead(t("costTitle"), t("costDesc"), "") +
      '<section class="panel"><div class="detail-grid">' +
      '<div class="detail-item"><span class="detail-label">' + esc(t("costTotalQty")) + '</span><span class="detail-value num" id="cost-total-qty">' + esc(formatQty(data.totalQuantity || 0)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("costTotalAmount")) + '</span><span class="detail-value num" id="cost-total-amount">' + esc(root.formatMoney(data.totalAmount || 0)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("costProdCost")) + '</span><span class="detail-value num" id="cost-prod-cost">' + esc(root.formatMoney(data.productionIssueCost || 0)) + "</span></div>" +
      '</div><div class="table-wrap"><table><thead><tr><th>' + esc(t("colMaterialCode")) + "</th><th>" + esc(t("colMaterialName")) + '</th><th class="num">' + esc(t("colQuantity")) + '</th><th class="num">' + esc(t("costAmount")) + '</th><th class="num">' + esc(t("costAvgCost")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="5" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div></section>";
  }
  root.registerPage("erp/cost/index", renderCost);

  // ==================== Day 8：自动折旧 ====================
  var depState = { periodId: "" };
  async function renderDepreciation(container) {
    var periodBody = await api("GET", "/api/v1/erp/fin/period-closes");
    var periods = (periodBody.data && periodBody.data.items) || [];
    if (!depState.periodId && periods.length) depState.periodId = String(periods[periods.length - 1].period_id);
    var query = "?page=1&pageSize=100&periodId=" + encodeURIComponent(depState.periodId);
    var body = await api("GET", "/api/v1/erp/fin/depreciations" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var summary = data.summary || {};
    var reload = function () { return renderDepreciation(container); };
    var rows = items.map(function (r) {
      var status = String(r.status || "");
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.asset_no || "—") + "</td>" +
        "<td>" + esc(r.asset_name || "—") + "</td>" +
        '<td class="mono">' + esc(String(r.fiscal_year || "") + "-" + String(r.period_no || "").padStart(2, "0")) + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.depreciation_amount)) + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.cumulative_depreciation)) + "</td>" +
        '<td><span class="tag ' + (status === "POSTED" ? "tag--ok" : "tag--warn") + '">' + esc(tEnum("depreciation", status)) + "</span></td>" +
        '<td class="mono">' + esc(r.posted_voucher_no || "—") + "</td></tr>"
      );
    }).join("");
    var periodOptions = periods.map(function (p) {
      return { value: String(p.period_id), label: p.fiscal_year + "-" + String(p.period_no).padStart(2, "0") + (p.period_name ? " · " + p.period_name : "") };
    });
    var actions = "";
    if (can("fin:depreciation:run")) actions += '<button type="button" class="btn" id="dep-run">' + esc(t("depRun")) + "</button>";
    if (can("fin:depreciation:post")) actions += '<button type="button" class="btn btn--primary" id="dep-post">' + esc(t("depPost")) + "</button>";
    container.innerHTML =
      pageHead(t("depTitle"), t("depDesc"), actions) +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<label class="field-label" for="dep-period">' + esc(t("colPeriod")) + "</label>" +
      selectHtml("dep-period", periodOptions, depState.periodId) +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: items.length })) + "</span></div>" +
      '<div class="detail-grid" id="dep-summary">' +
      '<div class="detail-item"><span class="detail-label">' + esc(t("depPlannedAmount")) + '</span><span class="detail-value num" id="dep-planned">' + esc(root.formatMoney(summary.planned_amount || 0)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("depPostedAmount")) + '</span><span class="detail-value num" id="dep-posted">' + esc(root.formatMoney(summary.posted_amount || 0)) + "</span></div>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colAssetNo")) + "</th><th>" + esc(t("colAssetName")) + "</th><th>" + esc(t("colPeriod")) + '</th><th class="num">' + esc(t("colDepAmount")) + '</th><th class="num">' + esc(t("colCumulativeDepreciation")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("colPostedVoucher")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div></section>";
    container.querySelector("#dep-period").addEventListener("change", function (e) { depState.periodId = e.target.value; reload(); });
    var doAction = async function (path, labelKey) {
      try {
        if (!(await root.confirm(t("docActionConfirm", { action: t(labelKey) }), t(labelKey)))) return;
        await api("POST", path, { periodId: depState.periodId });
        root.toast(t("docActionDone"), "success");
        await reload();
      } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
    };
    var runBtn = container.querySelector("#dep-run");
    if (runBtn) runBtn.addEventListener("click", function () { doAction("/api/v1/erp/fin/depreciations/run", "depRun"); });
    var postBtn = container.querySelector("#dep-post");
    if (postBtn) postBtn.addEventListener("click", function () { doAction("/api/v1/erp/fin/depreciations/post", "depPost"); });
  }
  root.registerPage("erp/fin_depreciation/index", renderDepreciation);

  // ==================== Day 8：往来核销 ====================
  var stlState = { page: 1, keyword: "", type: "ar" };
  async function renderSettlement(container) {
    var query = "?page=" + stlState.page + "&pageSize=10&keyword=" + encodeURIComponent(stlState.keyword) + "&type=" + encodeURIComponent(stlState.type);
    var body = await api("GET", "/api/v1/erp/fin/settlements" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && stlState.page > 1) { stlState.page = 1; return renderSettlement(container); }
    var reload = function () { return renderSettlement(container); };
    var rows = items.map(function (r) {
      var actions = "";
      if (can("fin:settlement:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(r.settlement_id) + '">' + esc(t("delete")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.settlement_no || "—") + "</td>" +
        '<td><span class="tag tag--info">' + esc(tEnum("direction", String(r.direction || "").trim())) + "</span></td>" +
        '<td class="mono">' + esc(r.invoice_no || "—") + "</td>" +
        '<td class="mono">' + esc(r.receipt_no || "—") + "</td>" +
        '<td class="num">' + esc(root.formatMoney(r.settle_amount)) + "</td>" +
        '<td class="num">' + esc(r.settle_date ? root.formatDate(r.settle_date) : "—") + "</td>" +
        "<td>" + esc(r.remark || "—") + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");
    container.innerHTML =
      pageHead(t("stlTitle"), t("stlDesc"), can("fin:settlement:add") ? '<button type="button" class="btn btn--primary" id="stl-new-btn">' + esc(t("stlNew")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="stl-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(stlState.keyword) + '">' +
      selectHtml("stl-type", [{ value: "ar", label: t("agingTypeAR") }, { value: "ap", label: t("agingTypeAP") }], stlState.type) +
      '<button type="button" class="btn" id="stl-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="stl-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colSettlementNo")) + "</th><th>" + esc(t("colDirection")) + "</th><th>" + esc(t("colInvoiceNo")) + "</th><th>" + esc(t("colReceiptNo")) + '</th><th class="num">' + esc(t("colAmount")) + '</th><th class="num">' + esc(t("stlDate")) + "</th><th>" + esc(t("colRemark")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" + pagerHtml("stl", stlState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#stl-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openSettlementEditor(reload); });
    container.querySelector("#stl-type").addEventListener("change", function (e) { stlState.type = e.target.value; stlState.page = 1; reload(); });
    var input = container.querySelector("#stl-search");
    var doSearch = function () { stlState.keyword = input.value.trim(); stlState.page = 1; reload(); };
    container.querySelector("#stl-search-btn").addEventListener("click", doSearch);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") doSearch(); });
    container.querySelector("#stl-reset-btn").addEventListener("click", function () { stlState.keyword = ""; stlState.type = "ar"; stlState.page = 1; reload(); });
    bindPager(container, "stl", stlState, pages, reload);
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        try {
          if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
          await api("DELETE", "/api/v1/erp/fin/settlements/" + id);
          root.toast(t("deletedOk"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  root.registerPage("erp/fin_settlement/index", renderSettlement);

  async function loadSettlementOptions(direction) {
    var agingBody = await api("GET", "/api/v1/erp/fin/aging?type=" + direction + "&asOf=" + todayStr());
    var invoices = ((agingBody.data || {}).rows) || [];
    var receiptsBody = await api("GET", "/api/v1/erp/fin/receipts?pageNum=1&pageSize=100&direction=" + direction.toUpperCase());
    var receipts = ((receiptsBody.data || {}).items) || [];
    receipts = receipts.filter(function (r) {
      return String(r.direction || "").trim() === direction.toUpperCase() && (Number(r.amount || 0) - Number(r.settled_amount || 0)) > 0;
    });
    return { invoices: invoices, receipts: receipts };
  }

  async function openSettlementEditor(onDone) {
    var modal = root.openModal({
      title: t("stlNew"),
      size: "lg",
      body:
        '<div class="form-grid">' +
        fieldHtml(t("stlDirection"), selectHtml("stl-direction", [{ value: "ar", label: t("agingTypeAR") }, { value: "ap", label: t("agingTypeAP") }], "ar"), { required: true }) +
        fieldHtml(t("stlInvoice"), '<select class="select" id="stl-invoice"></select>', { required: true }) +
        fieldHtml(t("stlReceipt"), '<select class="select" id="stl-receipt"></select>', { required: true }) +
        fieldHtml(t("stlAmount"), '<input class="input input--num" id="stl-amount" inputmode="decimal" value="">', { required: true }) +
        fieldHtml(t("stlDate"), '<input class="input" type="date" id="stl-date" value="' + esc(todayStr()) + '">') +
        fieldHtml(t("colRemark"), '<input class="input" id="stl-remark">', { full: true }) +
        '</div><p class="modal-error" id="stl-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "stl-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#stl-error");
            errEl.textContent = "";
            var direction = h.body.querySelector("#stl-direction").value;
            var invoiceId = h.body.querySelector("#stl-invoice").value;
            var receiptId = h.body.querySelector("#stl-receipt").value;
            var amount = h.body.querySelector("#stl-amount").value.trim();
            if (!invoiceId || !receiptId || !amount) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/fin/settlements", {
                direction: direction.toUpperCase(),
                invoiceId: invoiceId,
                receiptId: receiptId,
                settleAmount: amount,
                settleDate: h.body.querySelector("#stl-date").value || todayStr(),
                remark: h.body.querySelector("#stl-remark").value.trim(),
              });
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
    var fill = async function () {
      var direction = modal.body.querySelector("#stl-direction").value;
      var invoiceSelect = modal.body.querySelector("#stl-invoice");
      var receiptSelect = modal.body.querySelector("#stl-receipt");
      var data = await loadSettlementOptions(direction);
      invoiceSelect.innerHTML = '<option value="">—</option>' + data.invoices.map(function (r) {
        return '<option value="' + esc(r.invoice_id) + '" data-amount="' + esc(r.amount) + '">' + esc((r.doc_no || "") + " · " + (r.partner || "") + " · " + r.amount) + "</option>";
      }).join("");
      receiptSelect.innerHTML = '<option value="">—</option>' + data.receipts.map(function (r) {
        var remain = Number(r.amount || 0) - Number(r.settled_amount || 0);
        return '<option value="' + esc(r.receipt_id) + '">' + esc((r.receipt_no || "") + " · " + (r.payer_name || "") + " · " + remain.toFixed(2)) + "</option>";
      }).join("");
    };
    modal.body.querySelector("#stl-direction").addEventListener("change", function () { fill(); });
    modal.body.querySelector("#stl-invoice").addEventListener("change", function (e) {
      var opt = e.target.options[e.target.selectedIndex];
      var amountEl = modal.body.querySelector("#stl-amount");
      if (opt && opt.getAttribute("data-amount") && !amountEl.value) amountEl.value = opt.getAttribute("data-amount");
    });
    await fill();
  }

  // ==================== Day 8：仓储预留 ====================
  var rsvState = { page: 1, keyword: "", status: "" };
  async function renderReservations(container) {
    var query = "?page=" + rsvState.page + "&pageSize=10&keyword=" + encodeURIComponent(rsvState.keyword) + "&status=" + encodeURIComponent(rsvState.status);
    var body = await api("GET", "/api/v1/erp/wm/reservations" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && rsvState.page > 1) { rsvState.page = 1; return renderReservations(container); }
    var reload = function () { return renderReservations(container); };
    var tagOf = function (status) { return status === "ACTIVE" ? "tag--ok" : status === "RELEASED" ? "tag--muted" : status === "CONSUMED" ? "tag--info" : "tag--muted"; };
    var rows = items.map(function (r) {
      var status = String(r.status || "");
      var base = ' data-id="' + esc(r.reservation_id) + '">';
      var actions = "";
      if (status === "ACTIVE" && can("wm:reservation:release")) actions += '<button type="button" class="btn-link btn-link--warn" data-act="action" data-action="release"' + base + esc(t("rsvRelease")) + "</button>";
      if (status === "ACTIVE" && can("wm:reservation:consume")) actions += '<button type="button" class="btn-link btn-link--ok" data-act="action" data-action="consume"' + base + esc(t("rsvConsume")) + "</button>";
      if (can("wm:reservation:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete"' + base + esc(t("delete")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.reservation_no || "—") + "</td>" +
        "<td>" + esc((r.material_code || "") + " · " + (r.material_name || "")) + "</td>" +
        "<td>" + esc(r.warehouse_name || r.warehouse_code || "—") + "</td>" +
        '<td class="num">' + esc(formatQty(r.quantity)) + "</td>" +
        '<td><span class="tag ' + tagOf(status) + '">' + esc(tEnum("reservation", status)) + "</span></td>" +
        '<td class="mono">' + esc(r.source_doc_no || "—") + "</td>" +
        '<td class="num">' + esc(r.create_time ? root.formatDateTime(r.create_time) : "—") + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");
    var statusOptions = [{ value: "", label: t("allStatus") }, { value: "ACTIVE", label: tEnum("reservation", "ACTIVE") }, { value: "RELEASED", label: tEnum("reservation", "RELEASED") }, { value: "CONSUMED", label: tEnum("reservation", "CONSUMED") }];
    container.innerHTML =
      pageHead(t("rsvTitle"), t("rsvDesc"), can("wm:reservation:add") ? '<button type="button" class="btn btn--primary" id="rsv-new-btn">' + esc(t("rsvNew")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="rsv-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(rsvState.keyword) + '">' +
      selectHtml("rsv-status", statusOptions, rsvState.status) +
      '<button type="button" class="btn" id="rsv-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="rsv-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colReservationNo")) + "</th><th>" + esc(t("colMaterialName")) + "</th><th>" + esc(t("colWarehouse")) + '</th><th class="num">' + esc(t("colQuantity")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("colSourceDocNo")) + '</th><th class="num">' + esc(t("colCreatedAt")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" + pagerHtml("rsv", rsvState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#rsv-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openReservationEditor(reload); });
    container.querySelector("#rsv-status").addEventListener("change", function (e) { rsvState.status = e.target.value; rsvState.page = 1; reload(); });
    var input = container.querySelector("#rsv-search");
    var doSearch = function () { rsvState.keyword = input.value.trim(); rsvState.page = 1; reload(); };
    container.querySelector("#rsv-search-btn").addEventListener("click", doSearch);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") doSearch(); });
    container.querySelector("#rsv-reset-btn").addEventListener("click", function () { rsvState.keyword = ""; rsvState.status = ""; rsvState.page = 1; reload(); });
    bindPager(container, "rsv", rsvState, pages, reload);
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        try {
          if (act === "delete") {
            if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/erp/wm/reservations/" + id);
            root.toast(t("deletedOk"), "success");
            await reload();
            return;
          }
          var actionName = button.getAttribute("data-action");
          var label = t(actionName === "release" ? "rsvRelease" : "rsvConsume");
          if (!(await root.confirm(t("docActionConfirm", { action: label }), label, actionName === "consume"))) return;
          await api("POST", "/api/v1/erp/wm/reservations/" + id + "/actions/" + actionName);
          root.toast(t("docActionDone"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  root.registerPage("erp/reservation/index", renderReservations);

  async function openReservationEditor(onDone) {
    var options = await fetchOptions(true);
    root.openModal({
      title: t("rsvNew"),
      size: "lg",
      body:
        '<div class="form-grid">' +
        fieldHtml(t("colMaterialName"), selectHtml("rsv-material", docOptions(options, "material"), ""), { required: true }) +
        fieldHtml(t("colWarehouse"), selectHtml("rsv-warehouse", docOptions(options, "warehouse"), ""), { required: true }) +
        fieldHtml(t("colQuantity"), '<input class="input input--num" id="rsv-qty" inputmode="decimal" value="1">', { required: true }) +
        fieldHtml(t("colSourceDocNo"), '<input class="input" id="rsv-source">') +
        fieldHtml(t("colRemark"), '<input class="input" id="rsv-remark">', { full: true }) +
        '</div><p class="modal-error" id="rsv-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "rsv-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#rsv-error");
            errEl.textContent = "";
            var materialId = h.body.querySelector("#rsv-material").value;
            var warehouseId = h.body.querySelector("#rsv-warehouse").value;
            var qty = h.body.querySelector("#rsv-qty").value.trim();
            if (!materialId || !warehouseId || !qty) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/reservations", {
                materialId: materialId,
                warehouseId: warehouseId,
                quantity: qty,
                sourceDocNo: h.body.querySelector("#rsv-source").value.trim(),
                remark: h.body.querySelector("#rsv-remark").value.trim(),
              });
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  // ==================== Day 8：序列号规则 / 序列号 ====================
  registerDoc({
    route: "erp/wm_sn_rule/index", api: "/api/v1/erp/wm/sn-rules", perm: "wm:snrule", pk: "rule_id",
    titleKey: "snruleTitle", descKey: "snruleDesc", newKey: "newSnRule", editKey: "editSnRule",
    labels: { rule_code: "colRuleCode", rule_name: "colRuleName", rule_type: "colRuleType", prefix: "colPrefix", date_format: "colDateFormat", seq_length: "colSeqLength", seq_cycle: "colSeqCycle", check_digit_rule: "colCheckDigit", remark: "colRemark" },
    columns: [
      { col: "rule_code", mono: true, label: "colRuleCode" },
      { col: "rule_name", label: "colRuleName" },
      { col: "rule_type", label: "colRuleType" },
      { col: "prefix", mono: true, label: "colPrefix" },
      { col: "date_format", label: "colDateFormat" },
      { col: "seq_length", kind: "number", label: "colSeqLength" },
      { col: "seq_cycle", label: "colSeqCycle" },
    ],
    fields: [
      { col: "rule_code", kind: "text", required: true },
      { col: "rule_name", kind: "text", required: true },
      { col: "rule_type", kind: "text", def: "PRODUCT_SN" },
      { col: "prefix", kind: "text", def: "SN" },
      { col: "date_format", kind: "text", def: "yyyyMMdd" },
      { col: "seq_length", kind: "number", def: "4" },
      { col: "seq_cycle", kind: "text", def: "NONE" },
      { col: "check_digit_rule", kind: "text", def: "NONE" },
      { col: "remark", kind: "text", full: true },
    ],
  });

  async function openSnGenerate(onDone) {
    var options = await fetchOptions(true);
    var rulesBody = await api("GET", "/api/v1/erp/wm/sn-rules?page=1&pageSize=100&keyword=");
    var rules = (rulesBody.data && rulesBody.data.items) || [];
    var ruleOptions = [{ value: "", label: "—" }].concat(rules.map(function (r) {
      return { value: String(r.rule_id), label: (r.rule_code || "") + " · " + (r.rule_name || "") };
    }));
    root.openModal({
      title: t("snGenerateTitle"),
      size: "lg",
      body:
        '<div class="form-grid">' +
        fieldHtml(t("snRule"), selectHtml("sn-gen-rule", ruleOptions, rules.length ? String(rules[0].rule_id) : ""), { required: true }) +
        fieldHtml(t("colMaterialName"), selectHtml("sn-gen-material", docOptions(options, "material"), ""), { required: true }) +
        fieldHtml(t("colWarehouse"), selectHtml("sn-gen-warehouse", docOptions(options, "warehouse"), "")) +
        fieldHtml(t("colQuantity"), '<input class="input input--num" id="sn-gen-qty" inputmode="numeric" value="1">', { required: true }) +
        fieldHtml(t("colSourceDocNo"), '<input class="input" id="sn-gen-source">') +
        fieldHtml(t("colRemark"), '<input class="input" id="sn-gen-remark">', { full: true }) +
        '</div><p class="modal-error" id="sn-gen-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "sn-gen-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#sn-gen-error");
            errEl.textContent = "";
            var ruleId = h.body.querySelector("#sn-gen-rule").value;
            var materialId = h.body.querySelector("#sn-gen-material").value;
            var qty = h.body.querySelector("#sn-gen-qty").value.trim();
            if (!ruleId || !materialId || !qty) { errEl.textContent = t("billRequired"); return; }
            var payload = { ruleId: ruleId, materialId: materialId, quantity: qty, sourceDocNo: h.body.querySelector("#sn-gen-source").value.trim(), remark: h.body.querySelector("#sn-gen-remark").value.trim() };
            var warehouseId = h.body.querySelector("#sn-gen-warehouse").value;
            if (warehouseId) payload.warehouseId = warehouseId;
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/wm/sns/generate", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  registerDoc({
    route: "erp/wm_sn/index", api: "/api/v1/erp/wm/sns", perm: "wm:sn", pk: "sn_id",
    titleKey: "snTitle", descKey: "snDesc", newKey: "snNew", editKey: "snEdit",
    extraButtons: [{ id: "sn-generate-btn", labelKey: "snGenerate", perm: "wm:sn:generate", onClick: function (reload) { openSnGenerate(reload); } }],
    statusPrefix: "sn", statuses: ["REGISTERED", "IN_STOCK", "ISSUED", "SCRAPPED"], editable: [], filterable: true,
    tag: { REGISTERED: "tag--info", IN_STOCK: "tag--ok", ISSUED: "tag--ok", SCRAPPED: "tag--muted" },
    labels: { sn_code: "colSnCode", material_code: "colMaterialCode", material_name: "colMaterialName", batch_code: "colBatchCode", warehouse_name: "colWarehouse", source_doc_no: "colSourceDocNo", production_date: "colProductionDate", expiry_date: "colExpiryDate", remark: "colRemark" },
    columns: [
      { col: "sn_code", mono: true, label: "colSnCode" },
      { col: "material_code", label: "colMaterialCode" },
      { col: "material_name", label: "colMaterialName" },
      { col: "warehouse_name", label: "colWarehouse" },
      { col: "batch_code", label: "colBatchCode" },
      { col: "source_doc_no", label: "colSourceDocNo" },
    ],
    fields: [
      { col: "sn_code", kind: "text", required: true },
      { col: "material_id", kind: "material", required: true },
      { col: "warehouse_id", kind: "warehouse" },
      { col: "batch_code", kind: "text" },
      { col: "source_doc_no", kind: "text" },
      { col: "production_date", kind: "date" },
      { col: "expiry_date", kind: "date" },
      { col: "remark", kind: "text", full: true },
    ],
    actions: [
      { name: "issue", from: ["REGISTERED", "IN_STOCK"], label: "snIssue", kind: "ok" },
      { name: "scrap", from: ["REGISTERED", "IN_STOCK"], label: "snScrap", kind: "warn" },
    ],
  });

  // ==================== Day 8：MRP BOM 展开 ====================
  async function openMrpExplode(onDone) {
    var options = await fetchOptions(true);
    root.openModal({
      title: t("mrpExplodeTitle"),
      size: "lg",
      body:
        '<div class="form-grid">' +
        fieldHtml(t("mrpParentMaterial"), selectHtml("mrp-parent", docOptions(options, "material"), ""), { required: true }) +
        fieldHtml(t("mrpParentQty"), '<input class="input input--num" id="mrp-qty" inputmode="decimal" value="1">', { required: true }) +
        fieldHtml(t("colRequirementDate"), '<input class="input" type="date" id="mrp-date" value="' + esc(todayStr()) + '">') +
        fieldHtml(t("colPlannerName"), '<input class="input" id="mrp-planner" value="admin">') +
        fieldHtml(t("colRemark"), '<input class="input" id="mrp-remark">', { full: true }) +
        '</div><p class="modal-error" id="mrp-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "mrp-explode-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#mrp-error");
            errEl.textContent = "";
            var materialId = h.body.querySelector("#mrp-parent").value;
            var qty = h.body.querySelector("#mrp-qty").value.trim();
            if (!materialId || !qty) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              await api("POST", "/api/v1/erp/prd/mrps/explode", {
                materialId: materialId,
                quantity: qty,
                requirementDate: h.body.querySelector("#mrp-date").value || todayStr(),
                plannerName: h.body.querySelector("#mrp-planner").value.trim(),
                remark: h.body.querySelector("#mrp-remark").value.trim(),
              });
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  // ==================== Day 9：字段级权限 / 在线用户 / 缓存监控 ====================
  var fpState = { page: 1, keyword: "" };
  async function renderFieldPerms(container) {
    var query = "?page=" + fpState.page + "&pageSize=10&keyword=" + encodeURIComponent(fpState.keyword);
    var body = await api("GET", "/api/v1/system/field-perms" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && fpState.page > 1) { fpState.page = 1; return renderFieldPerms(container); }
    var reload = function () { return renderFieldPerms(container); };
    var rows = items.map(function (r) {
      var actions = "";
      if (can("system:field:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(r.perm_id) + '">' + esc(t("edit")) + "</button>";
      if (can("system:field:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(r.perm_id) + '">' + esc(t("delete")) + "</button>";
      var typeClass = r.perm_type === "HIDDEN" ? "tag--danger" : "tag--warn";
      return (
        "<tr>" +
        '<td class="mono">' + esc(r.role_key) + "</td>" +
        '<td class="mono">' + esc(r.table_name) + "</td>" +
        '<td class="mono">' + esc(r.field_name) + "</td>" +
        '<td><span class="tag ' + typeClass + '">' + esc(r.perm_type === "HIDDEN" ? t("permHidden") : t("permReadonly")) + "</span></td>" +
        "<td>" + esc(r.remark || "—") + "</td>" +
        '<td class="num">' + esc(root.formatDateTime(r.create_time)) + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");
    container.innerHTML =
      pageHead(t("fieldPermTitle"), t("fieldPermDesc"), can("system:field:add") ? '<button type="button" class="btn btn--primary" id="fp-new-btn">' + esc(t("newFieldPerm")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="fp-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(fpState.keyword) + '">' +
      '<button type="button" class="btn" id="fp-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="fp-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colRoleKey")) + "</th><th>" + esc(t("colTableName")) + "</th><th>" + esc(t("colFieldName")) + "</th><th>" + esc(t("colPermType")) + "</th><th>" + esc(t("colRemark")) + '</th><th class="num">' + esc(t("colCreatedAt")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>" + pagerHtml("fp", fpState.page, pages, total) + "</section>";
    var newBtn = container.querySelector("#fp-new-btn");
    if (newBtn) newBtn.addEventListener("click", function () { openFieldPermEditor(null, reload); });
    var input = container.querySelector("#fp-search");
    var go = function () { fpState.keyword = input.value.trim(); fpState.page = 1; reload(); };
    container.querySelector("#fp-search-btn").addEventListener("click", go);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") go(); });
    container.querySelector("#fp-reset-btn").addEventListener("click", function () { fpState.keyword = ""; fpState.page = 1; reload(); });
    bindPager(container, "fp", fpState, pages, reload);
    var byId = {};
    items.forEach(function (r) { byId[String(r.perm_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        try {
          if (act === "edit") { openFieldPermEditor(byId[String(id)], reload); return; }
          if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
          await api("DELETE", "/api/v1/system/field-perms/" + id);
          root.toast(t("deletedOk"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  function openFieldPermEditor(row, onDone) {
    var isEdit = !!row;
    var roleOptions = ["admin", "buyer", "keeper", "finance", "translator"].map(function (key) { return { value: key, label: key }; });
    var typeOptions = [{ value: "HIDDEN", label: t("permHidden") }, { value: "READONLY", label: t("permReadonly") }];
    root.openModal({
      title: isEdit ? t("editFieldPerm") : t("newFieldPerm"),
      body:
        '<div class="form-grid">' +
        fieldHtml(t("fpRole"), selectHtml("fp-role", roleOptions, row ? row.role_key : "buyer"), { required: true }) +
        fieldHtml(t("fpTable"), '<input class="input" id="fp-table" placeholder="bd_material" value="' + esc(row ? row.table_name : "") + '">', { required: true }) +
        fieldHtml(t("fpField"), '<input class="input" id="fp-field" placeholder="standard_cost" value="' + esc(row ? row.field_name : "") + '">', { required: true }) +
        fieldHtml(t("fpType"), selectHtml("fp-type", typeOptions, row ? row.perm_type : "HIDDEN"), { required: true }) +
        fieldHtml(t("colRemark"), '<input class="input" id="fp-remark" value="' + esc(row ? row.remark || "" : "") + '">', { full: true }) +
        '</div><p class="modal-error" id="fp-error"></p>',
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"), kind: "primary", id: "fp-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#fp-error");
            errEl.textContent = "";
            var payload = {
              roleKey: h.body.querySelector("#fp-role").value,
              tableName: h.body.querySelector("#fp-table").value.trim(),
              fieldName: h.body.querySelector("#fp-field").value.trim(),
              permType: h.body.querySelector("#fp-type").value,
              remark: h.body.querySelector("#fp-remark").value.trim(),
            };
            if (!payload.tableName || !payload.fieldName) { errEl.textContent = t("billRequired"); return; }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/system/field-perms/" + row.perm_id, payload);
              else await api("POST", "/api/v1/system/field-perms", payload);
              root.toast(t("savedOk"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }
  root.registerPage("system/field-perms", renderFieldPerms);

  var onlineState = { page: 1, keyword: "" };
  async function renderOnlineUsers(container) {
    var query = "?page=" + onlineState.page + "&pageSize=50&keyword=" + encodeURIComponent(onlineState.keyword);
    var body = await api("GET", "/api/v1/system/online-users" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var reload = function () { return renderOnlineUsers(container); };
    var rows = items.map(function (r) {
      var actions = "";
      if (can("system:online:force")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="kick" data-id="' + esc(r.session_id) + '">' + esc(t("onlineKick")) + "</button>";
      return (
        "<tr>" +
        '<td class="mono">' + esc(String(r.session_id || "").slice(0, 18)) + "…</td>" +
        "<td>" + esc(r.user_name || "—") + "</td>" +
        '<td class="mono">' + esc(r.tenant_id || "—") + "</td>" +
        '<td class="mono">' + esc(r.ipaddr || "—") + "</td>" +
        '<td class="num">' + esc(root.formatDateTime(r.login_time)) + "</td>" +
        '<td class="num">' + esc(root.formatDateTime(r.last_seen)) + "</td>" +
        '<td class="actions-cell">' + (actions || "—") + "</td></tr>"
      );
    }).join("");
    container.innerHTML =
      pageHead(t("onlineTitle"), t("onlineDesc"), "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="online-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(onlineState.keyword) + '">' +
      '<button type="button" class="btn" id="online-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="online-refresh-btn">' + esc(t("cacheRefresh")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("onlineBackend")) + ": " + esc(data.backend || "—") + " · " + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colSessionId")) + "</th><th>" + esc(t("colUserName")) + "</th><th>" + esc(t("colTenantId")) + "</th><th>" + esc(t("colIpaddr")) + '</th><th class="num">' + esc(t("colLoginTime")) + '</th><th class="num">' + esc(t("colLastSeen")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div></section>";
    var input = container.querySelector("#online-search");
    var go = function () { onlineState.keyword = input.value.trim(); reload(); };
    container.querySelector("#online-search-btn").addEventListener("click", go);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") go(); });
    container.querySelector("#online-refresh-btn").addEventListener("click", reload);
    Array.prototype.forEach.call(container.querySelectorAll('[data-act="kick"]'), function (button) {
      button.addEventListener("click", async function () {
        try {
          if (!(await root.confirm(t("docActionConfirm", { action: t("onlineKick") }), t("onlineKick"), true))) return;
          await api("DELETE", "/api/v1/system/online-users/" + encodeURIComponent(button.getAttribute("data-id")));
          root.toast(t("docActionDone"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  root.registerPage("system/online-users", renderOnlineUsers);

  async function renderCacheMonitor(container) {
    var body = await api("GET", "/api/v1/system/cache");
    var data = body.data || {};
    var counts = data.counts || {};
    var reload = function () { return renderCacheMonitor(container); };
    var clearBtn = function (id, label, scope) {
      if (!can("system:cache:clear")) return "";
      return '<button type="button" class="btn" id="' + id + '" data-scope="' + scope + '">' + esc(label) + "</button>";
    };
    container.innerHTML =
      pageHead(t("cacheTitle"), t("cacheDesc"), '<button type="button" class="btn" id="cache-refresh">' + esc(t("cacheRefresh")) + "</button>") +
      '<section class="panel"><div class="detail-grid" id="cache-cards">' +
      '<div class="detail-item"><span class="detail-label">' + esc(t("cacheBackend")) + '</span><span class="detail-value" id="cache-backend">' + esc(data.backend || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("cacheCaptcha")) + '</span><span class="detail-value num" id="cache-captcha">' + esc(counts.captcha === undefined ? 0 : counts.captcha) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("cacheLoginGuard")) + '</span><span class="detail-value num" id="cache-login-guard">' + esc(counts.loginGuard === undefined ? 0 : counts.loginGuard) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("cacheSessions")) + '</span><span class="detail-value num" id="cache-sessions">' + esc(counts.sessions === undefined ? 0 : counts.sessions) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("cacheRevoked")) + '</span><span class="detail-value num" id="cache-revoked">' + esc(counts.revoked === undefined ? 0 : counts.revoked) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("cacheTotal")) + '</span><span class="detail-value num" id="cache-total">' + esc(data.total === undefined ? 0 : data.total) + "</span></div>" +
      '</div><div class="toolbar"><div class="toolbar-group">' +
      clearBtn("cache-clear-captcha", t("cacheClearCaptcha"), "captcha") +
      clearBtn("cache-clear-guard", t("cacheClearGuard"), "guard") +
      clearBtn("cache-clear-revoked", t("cacheClearRevoked"), "revoked") +
      '</div></div></section>';
    container.querySelector("#cache-refresh").addEventListener("click", reload);
    Array.prototype.forEach.call(container.querySelectorAll("[data-scope]"), function (button) {
      button.addEventListener("click", async function () {
        try {
          await api("POST", "/api/v1/system/cache/clear?scope=" + encodeURIComponent(button.getAttribute("data-scope")));
          root.toast(t("docActionDone"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }
  root.registerPage("system/cache", renderCacheMonitor);

  // ==================== Day 10：BOM 替代料弹窗 / 支付对账汇总 ====================
  async function openBomAlternatives(bomRow) {
    var options = await fetchOptions(true);
    var detail = (await api("GET", "/api/v1/erp/prd/boms/" + bomRow.bom_id)).data || {};
    var altRes = await api("GET", "/api/v1/erp/prd/boms/" + bomRow.bom_id + "/alternatives");
    var items = (altRes.data && altRes.data.items) || [];
    var lines = detail.lines || [];
    var detailOptions = [{ value: "", label: "—" }].concat(lines.map(function (l) {
      return { value: String(l.detail_id), label: (l.material_code || "") + " · " + (l.material_name || "") + " × " + l.quantity_per_parent };
    }));
    var rows = items.map(function (r) {
      return (
        "<tr>" +
        '<td class="mono">' + esc((r.detail_material_code || "") + " " + (r.detail_material_name || "")) + "</td>" +
        '<td class="mono">' + esc((r.alt_material_code || "") + " " + (r.alt_material_name || "")) + "</td>" +
        '<td class="num">' + esc(formatQty(r.alt_quantity)) + "</td>" +
        '<td class="num">' + esc(r.priority) + "</td>" +
        "<td>" + esc(r.substitution_type || "—") + "</td>" +
        "<td>" + esc(r.remark || "—") + "</td>" +
        '<td class="actions-cell">' + (can("prd:bom:alternate") ? '<button type="button" class="btn-link btn-link--danger" data-alt-del="' + esc(r.alternative_id) + '">' + esc(t("delete")) + "</button>" : "—") + "</td></tr>"
      );
    }).join("");
    var body = '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colBomDetailMaterial")) + "</th><th>" + esc(t("colAltMaterial")) + '</th><th class="num">' + esc(t("colAltQty")) + '</th><th class="num">' + esc(t("colPriority")) + "</th><th>" + esc(t("colSubstitutionType")) + "</th><th>" + esc(t("colRemark")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") + "</tbody></table></div>";
    var footer = [];
    if (can("prd:bom:alternate")) {
      body += '<div class="modal-subhead"><h4 class="panel-title">' + esc(t("bomAltAdd")) + '</h4></div><div class="form-grid">' +
        fieldHtml(t("colBomDetailMaterial"), selectHtml("alt-detail", detailOptions, ""), { required: true }) +
        fieldHtml(t("colAltMaterial"), selectHtml("alt-material", docOptions(options, "material"), ""), { required: true }) +
        fieldHtml(t("colAltQty"), '<input class="input input--num" id="alt-qty" inputmode="decimal" value="1">', { required: true }) +
        fieldHtml(t("colPriority"), '<input class="input input--num" id="alt-priority" inputmode="numeric" value="1">') +
        fieldHtml(t("colSubstitutionType"), selectHtml("alt-type", [{ value: "FULL", label: "FULL" }, { value: "PARTIAL", label: "PARTIAL" }], "FULL")) +
        fieldHtml(t("colRemark"), '<input class="input" id="alt-remark">', { full: true }) +
        '</div><p class="modal-error" id="alt-error"></p>';
      footer.push({ label: t("bomAltAdd"), kind: "primary", id: "alt-add", onClick: async function (h, btn) {
        var errEl = h.body.querySelector("#alt-error"); errEl.textContent = "";
        var detailId = h.body.querySelector("#alt-detail").value;
        var altMaterialId = h.body.querySelector("#alt-material").value;
        var qty = h.body.querySelector("#alt-qty").value.trim();
        if (!detailId || !altMaterialId || !qty) { errEl.textContent = t("billRequired"); return; }
        btn.disabled = true;
        try {
          await api("POST", "/api/v1/erp/prd/boms/" + bomRow.bom_id + "/alternatives", { detailId: detailId, altMaterialId: altMaterialId, altQuantity: qty, priority: h.body.querySelector("#alt-priority").value.trim() || "1", substitutionType: h.body.querySelector("#alt-type").value, remark: h.body.querySelector("#alt-remark").value.trim() });
          root.toast(t("savedOk"), "success");
          h.close();
          await openBomAlternatives(bomRow);
        } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
      } });
    }
    footer.push({ label: t("close"), onClick: function (h) { h.close(); } });
    var modal = root.openModal({ title: t("bomAlternativesTitle") + (bomRow.bom_version ? " · " + bomRow.bom_version : ""), size: "xl", body: body, footer: footer });
    Array.prototype.forEach.call(modal.body.querySelectorAll("[data-alt-del]"), function (button) {
      button.addEventListener("click", async function () {
        try {
          if (!(await root.confirm(t("confirmDeleteMsg"), t("delete"), true))) return;
          await api("DELETE", "/api/v1/erp/prd/bom-alternatives/" + button.getAttribute("data-alt-del"));
          root.toast(t("deletedOk"), "success");
          modal.close();
          await openBomAlternatives(bomRow);
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  async function openPaySummary() {
    var res = await api("GET", "/api/v1/erp/pay/orders/summary");
    var data = res.data || {};
    var items = data.items || [];
    var total = data.total || {};
    var rows = items.map(function (r) {
      return "<tr><td>" + esc(tEnum("pay", r.status)) + '</td><td class="num">' + esc(r.cnt) + '</td><td class="num">' + esc(root.formatMoney(r.total_amount)) + '</td><td class="num">' + esc(root.formatMoney(r.actual_amount)) + "</td></tr>";
    }).join("");
    rows += '<tr style="font-weight:600"><td>' + esc(t("totalRow")) + '</td><td class="num">' + esc(total.cnt || 0) + '</td><td class="num">' + esc(root.formatMoney(total.total_amount || 0)) + '</td><td class="num">' + esc(root.formatMoney(total.actual_amount || 0)) + "</td></tr>";
    root.openModal({
      title: t("paySummaryTitle"),
      size: "lg",
      body: '<div id="pay-summary-panel"><div class="table-wrap"><table><thead><tr><th>' + esc(t("paySummaryStatus")) + '</th><th class="num">' + esc(t("paySummaryCount")) + '</th><th class="num">' + esc(t("paySummaryTotal")) + '</th><th class="num">' + esc(t("paySummaryActual")) + "</th></tr></thead><tbody>" + rows + "</tbody></table></div></div>",
      footer: [{ label: t("close"), onClick: function (h) { h.close(); } }],
    });
  }

  root.registerPage("erp/requisition/index", renderRequisitions);
  root.registerPage("erp/purchase/index", renderPurchase);
  root.registerPage("erp/sales-issue/index", renderSalesIssue);
  root.registerPage("erp/stock/index", renderStock);
  root.registerPage("erp/stock-tx/index", renderStockTx);
  root.registerPage("erp/work-order/index", renderWorkOrders);
})();
