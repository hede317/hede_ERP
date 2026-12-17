(function () {
  "use strict";

  // hede_ERP 财务中心页面（注册到 hede_ERP.pages）：
  // 会计科目 / 记账凭证（录入、过账、反过账）/ 收付款单 / 试算平衡 / 资产负债表 / 利润表。
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;

  // ==================== 共享工具 ====================
  var accountsCache = null;
  var periodsCache = null;
  var periodState = { fiscalYear: null, periodNo: null };
  var voucherState = { page: 1, keyword: "", status: "" };
  var receiptState = { page: 1, keyword: "", direction: "" };

  var VOUCHER_TAG = { DRAFT: "tag--muted", POSTED: "tag--ok", VOIDED: "tag--danger", CANCELLED: "tag--danger" };
  var RECEIPT_TAG = { SETTLED: "tag--ok", CONFIRMED: "tag--info", DRAFT: "tag--muted", CANCELLED: "tag--danger" };

  async function fetchAccounts(force) {
    if (accountsCache && !force) return accountsCache;
    var body = await api("GET", "/api/v1/erp/fin/accounts");
    accountsCache = Array.isArray(body.data) ? body.data : [];
    return accountsCache;
  }

  async function fetchPeriods() {
    if (periodsCache) return periodsCache;
    var body = await api("GET", "/api/v1/erp/fin/periods");
    periodsCache = Array.isArray(body.data) ? body.data : [];
    if (periodState.fiscalYear === null && periodsCache.length) {
      var last = periodsCache[periodsCache.length - 1];
      periodState.fiscalYear = last.fiscal_year;
      periodState.periodNo = last.period_no;
    }
    return periodsCache;
  }

  function todayStr() {
    var d = new Date();
    var pad = function (n) { return n < 10 ? "0" + n : String(n); };
    return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate());
  }

  function toCents(value) {
    var text = String(value === null || value === undefined ? "" : value).trim();
    if (!/^-?\d+(\.\d{1,2})?$/.test(text)) return NaN;
    var negative = text.charAt(0) === "-";
    if (negative) text = text.slice(1);
    var parts = text.split(".");
    var frac = ((parts[1] || "") + "00").slice(0, 2);
    var cents = Number(parts[0]) * 100 + Number(frac);
    return negative ? -cents : cents;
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
          var selected = String(o.value) === String(selectedValue) ? " selected" : "";
          return '<option value="' + esc(o.value) + '"' + selected + ">" + esc(o.label) + "</option>";
        })
        .join("") +
      "</select>"
    );
  }

  function periodToolbarHtml() {
    var options = (periodsCache || []).map(function (p) {
      return {
        value: p.fiscal_year + "-" + p.period_no,
        label: t("periodOption", { year: p.fiscal_year, no: p.period_no }),
      };
    });
    var current = periodState.fiscalYear + "-" + periodState.periodNo;
    return (
      '<div class="toolbar">' +
      '<label class="toolbar-group"><span class="field-label">' + esc(t("period")) + "</span>" +
      selectHtml("period-select", options, current) + "</label>" +
      "</div>"
    );
  }

  function bindPeriodSelect(container, reload) {
    var sel = container.querySelector("#period-select");
    if (!sel) return;
    sel.addEventListener("change", function () {
      var parts = sel.value.split("-");
      periodState.fiscalYear = Number(parts[0]);
      periodState.periodNo = Number(parts[1]);
      reload();
    });
  }

  // ==================== 会计科目 ====================
  async function renderAccounts(container) {
    var accounts = await fetchAccounts(true);
    var reload = function () { return renderAccounts(container); };
    var rows = accounts
      .map(function (a) {
        return (
          "<tr>" +
          '<td class="mono">' + esc(a.account_code) + "</td>" +
          "<td>" + esc(a.account_name) + "</td>" +
          '<td><span class="tag tag--info">' + esc(root.tEnum("accountType", a.account_type)) + "</span></td>" +
          "<td>" + esc(root.tEnum("dir", a.balance_dir)) + "</td>" +
          '<td class="mono">' + esc(a.currency || "CNY") + "</td>" +
          '<td><span class="tag ' + (String(a.status) === "0" ? "tag--ok" : "tag--muted") + '">' +
          esc(String(a.status) === "0" ? t("statusEnabled") : t("statusDisabled")) + "</span></td>" +
          '<td class="actions-cell">' +
          '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(a.account_id) + '">' + esc(t("edit")) + "</button>" +
          '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(a.account_id) + '">' + esc(t("delete")) + "</button>" +
          "</td></tr>"
        );
      })
      .join("");

    container.innerHTML =
      pageHead(t("accountsTitle"), t("accountsDesc"), '<button type="button" class="btn btn--primary" id="btn-new-account">' + esc(t("addAccount")) + "</button>") +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">' + esc(t("accountsTitle")) + "</h2>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: accounts.length })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colAccountCode")) + "</th><th>" + esc(t("colAccountName")) + "</th><th>" + esc(t("colAccountType")) + "</th>" +
      "<th>" + esc(t("colBalanceDir")) + "</th><th>" + esc(t("colCurrency")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div></section>";

    var byId = {};
    accounts.forEach(function (a) { byId[String(a.account_id)] = a; });

    container.querySelector("#btn-new-account").addEventListener("click", function () {
      openAccountModal(null, reload);
    });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var account = byId[button.getAttribute("data-id")];
        if (!account) return;
        if (button.getAttribute("data-act") === "edit") {
          openAccountModal(account, reload);
          return;
        }
        var ok = await root.confirm(t("confirmDeleteAccount"), t("delete"), true);
        if (!ok) return;
        try {
          await api("DELETE", "/api/v1/erp/fin/accounts/" + account.account_id);
          root.toast(t("deletedOk"), "success");
          accountsCache = null;
          await reload();
        } catch (error) {
          root.toast(t("opFailed", { msg: error.message }), "error");
        }
      });
    });
  }

  function openAccountModal(account, onDone) {
    var isEdit = !!account;
    var typeOptions = ["ASSET", "LIABILITY", "EQUITY", "COST", "INCOME", "EXPENSE"].map(function (value) {
      return { value: value, label: root.tEnum("accountType", value) };
    });
    var dirOptions = ["DEBIT", "CREDIT"].map(function (value) {
      return { value: value, label: root.tEnum("dir", value) };
    });
    var statusOptions = [
      { value: "0", label: t("statusEnabled") },
      { value: "1", label: t("statusDisabled") },
    ];
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formCode"), '<input class="input" id="acc-code" value="' + esc(isEdit ? account.account_code : "") + '"' + (isEdit ? " disabled" : "") + ">", { required: !isEdit }) +
      fieldHtml(t("formName"), '<input class="input" id="acc-name" value="' + esc(isEdit ? account.account_name : "") + '">', { required: true }) +
      fieldHtml(t("formType"), selectHtml("acc-type", typeOptions, isEdit ? account.account_type : "ASSET"), { required: !isEdit }) +
      fieldHtml(t("formDir"), selectHtml("acc-dir", dirOptions, isEdit ? account.balance_dir : "DEBIT")) +
      fieldHtml(t("formCurrency"), '<input class="input" id="acc-currency" value="' + esc(isEdit ? account.currency || "CNY" : "CNY") + '"' + (isEdit ? " disabled" : "") + ">") +
      (isEdit
        ? fieldHtml(t("colStatus"), selectHtml("acc-status", statusOptions, String(account.status) === "0" ? "0" : "1"))
        : "") +
      '</div><p class="modal-error" id="acc-error"></p>';

    root.openModal({
      title: isEdit ? t("editAccount") : t("addAccount"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "acc-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#acc-error");
            errEl.textContent = "";
            var code = h.body.querySelector("#acc-code").value.trim();
            var name = h.body.querySelector("#acc-name").value.trim();
            var type = h.body.querySelector("#acc-type").value;
            var dir = h.body.querySelector("#acc-dir").value;
            var currency = h.body.querySelector("#acc-currency").value.trim() || "CNY";
            if (!isEdit && !code) {
              errEl.textContent = t("requiredField", { field: t("formCode") });
              return;
            }
            if (!name) {
              errEl.textContent = t("requiredField", { field: t("formName") });
              return;
            }
            var payload;
            if (isEdit) {
              payload = { name: name, balanceDir: dir, status: h.body.querySelector("#acc-status").value };
            } else {
              payload = { accountCode: code, name: name, accountType: type, balanceDir: dir, currency: currency };
            }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/fin/accounts/" + account.account_id, payload);
              else await api("POST", "/api/v1/erp/fin/accounts", payload);
              root.toast(t("savedOk"), "success");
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

  // ==================== 记账凭证 ====================
  async function renderVouchers(container) {
    var query =
      "?page=" + voucherState.page + "&pageSize=10" +
      "&keyword=" + encodeURIComponent(voucherState.keyword) +
      "&status=" + encodeURIComponent(voucherState.status);
    var body = await api("GET", "/api/v1/erp/fin/vouchers" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pageSize = Number(data.page_size) || 10;
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (items.length === 0 && total > 0 && voucherState.page > 1) {
      voucherState.page = 1;
      return renderVouchers(container);
    }
    var reload = function () { return renderVouchers(container); };

    var rows = items
      .map(function (v) {
        var status = String(v.status || "");
        var tag = VOUCHER_TAG[status] || "tag--muted";
        var actions =
          '<button type="button" class="btn-link" data-act="detail" data-id="' + esc(v.voucher_id) + '">' + esc(t("detail")) + "</button>";
        if (status === "DRAFT") {
          actions +=
            '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(v.voucher_id) + '">' + esc(t("edit")) + "</button>" +
            '<button type="button" class="btn-link btn-link--ok" data-act="post" data-id="' + esc(v.voucher_id) + '">' + esc(t("postVoucher")) + "</button>" +
            '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(v.voucher_id) + '">' + esc(t("delete")) + "</button>";
        } else if (status === "POSTED") {
          actions +=
            '<button type="button" class="btn-link btn-link--warn" data-act="unpost" data-id="' + esc(v.voucher_id) + '">' + esc(t("unpostVoucher")) + "</button>";
        }
        var periodText = v.fiscal_year ? t("periodOption", { year: v.fiscal_year, no: v.period_no }) : "—";
        var sourceText = root.tEnum("source", v.voucher_source);
        if (v.source_no) sourceText += " · " + v.source_no;
        return (
          "<tr>" +
          '<td class="mono">' + esc(v.voucher_no) + "</td>" +
          '<td class="num">' + esc(root.formatDate(v.voucher_date)) + "</td>" +
          "<td>" + esc(periodText) + "</td>" +
          "<td>" + esc(sourceText) + "</td>" +
          '<td class="num">' + esc(root.formatMoney(v.total_debit)) + "</td>" +
          '<td class="num">' + esc(root.formatMoney(v.total_credit)) + "</td>" +
          '<td class="num">' + esc(v.line_count === null || v.line_count === undefined ? "—" : v.line_count) + "</td>" +
          '<td><span class="cell-clip" title="' + esc(v.remark || "") + '">' + esc(v.remark || "—") + "</span></td>" +
          '<td><span class="tag ' + tag + '">' + esc(root.tEnum("voucher", status)) + "</span></td>" +
          '<td class="actions-cell">' + actions + "</td>" +
          "</tr>"
        );
      })
      .join("");

    var statusOptions = [
      { value: "", label: t("allStatus") },
      { value: "DRAFT", label: root.tEnum("voucher", "DRAFT") },
      { value: "POSTED", label: root.tEnum("voucher", "POSTED") },
    ];
    container.innerHTML =
      pageHead(t("vouchersTitle"), t("vouchersDesc"), '<button type="button" class="btn btn--primary" id="btn-new-voucher">' + esc(t("newVoucher")) + "</button>") +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="voucher-search" placeholder="' + esc(t("searchVoucher")) + '" value="' + esc(voucherState.keyword) + '">' +
      selectHtml("voucher-status", statusOptions, voucherState.status) +
      '<button type="button" class="btn" id="btn-voucher-search">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="btn-voucher-reset">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colVoucherNo")) + "</th><th>" + esc(t("colVoucherDate")) + "</th><th>" + esc(t("colPeriod")) + "</th>" +
      "<th>" + esc(t("colSource")) + '</th><th class="num">' + esc(t("colDebitTotal")) + '</th><th class="num">' + esc(t("colCreditTotal")) + "</th>" +
      '<th class="num">' + esc(t("colLines")) + "</th><th>" + esc(t("colRemark")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="10" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      '<div class="pager">' +
      '<span>' + esc(t("totalRecords", { n: total })) + "</span>" +
      '<div class="pager-group">' +
      '<button type="button" class="btn btn--sm" id="voucher-prev"' + (voucherState.page <= 1 ? " disabled" : "") + ">" + esc(t("prev")) + "</button>" +
      "<span>" + esc(t("pageInfo", { page: voucherState.page, pages: pages })) + "</span>" +
      '<button type="button" class="btn btn--sm" id="voucher-next"' + (voucherState.page >= pages ? " disabled" : "") + ">" + esc(t("next")) + "</button>" +
      "</div></div></section>";

    var byId = {};
    items.forEach(function (v) { byId[String(v.voucher_id)] = v; });

    var searchInput = container.querySelector("#voucher-search");
    var doSearch = function () {
      voucherState.keyword = searchInput.value.trim();
      voucherState.status = container.querySelector("#voucher-status").value;
      voucherState.page = 1;
      reload();
    };
    container.querySelector("#btn-voucher-search").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) {
      if (event.key === "Enter") doSearch();
    });
    container.querySelector("#btn-voucher-reset").addEventListener("click", function () {
      voucherState.keyword = "";
      voucherState.status = "";
      voucherState.page = 1;
      reload();
    });
    var prevBtn = container.querySelector("#voucher-prev");
    var nextBtn = container.querySelector("#voucher-next");
    if (prevBtn) {
      prevBtn.addEventListener("click", function () {
        if (voucherState.page > 1) {
          voucherState.page -= 1;
          reload();
        }
      });
    }
    if (nextBtn) {
      nextBtn.addEventListener("click", function () {
        if (voucherState.page < pages) {
          voucherState.page += 1;
          reload();
        }
      });
    }
    container.querySelector("#btn-new-voucher").addEventListener("click", function () {
      openVoucherEditor(null, reload);
    });

    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var act = button.getAttribute("data-act");
        var voucher = byId[id];
        if (!voucher) return;
        if (act === "detail") {
          openVoucherDetail(voucher.voucher_id, reload);
        } else if (act === "edit") {
          openVoucherEditor(voucher.voucher_id, reload);
        } else if (act === "post") {
          var okPost = await root.confirm(t("confirmPostVoucher"), t("postVoucher"));
          if (!okPost) return;
          try {
            await api("POST", "/api/v1/erp/fin/vouchers/" + voucher.voucher_id + "/post");
            root.toast(t("voucherPostedOk"), "success");
            await reload();
          } catch (error) {
            root.toast(t("opFailed", { msg: error.message }), "error");
          }
        } else if (act === "unpost") {
          var okUnpost = await root.confirm(t("confirmUnpostVoucher"), t("unpostVoucher"));
          if (!okUnpost) return;
          try {
            await api("POST", "/api/v1/erp/fin/vouchers/" + voucher.voucher_id + "/unpost");
            root.toast(t("voucherUnpostedOk"), "success");
            await reload();
          } catch (error) {
            root.toast(t("opFailed", { msg: error.message }), "error");
          }
        } else if (act === "delete") {
          var okDelete = await root.confirm(t("confirmDeleteVoucher"), t("delete"), true);
          if (!okDelete) return;
          try {
            await api("DELETE", "/api/v1/erp/fin/vouchers/" + voucher.voucher_id);
            root.toast(t("voucherDeletedOk"), "success");
            await reload();
          } catch (error) {
            root.toast(t("opFailed", { msg: error.message }), "error");
          }
        }
      });
    });
  }

  async function openVoucherDetail(voucherId, onChanged) {
    var body = await api("GET", "/api/v1/erp/fin/vouchers/" + voucherId);
    var v = body.data || {};
    var status = String(v.status || "");
    var tag = VOUCHER_TAG[status] || "tag--muted";
    var periodText = v.fiscal_year ? t("periodOption", { year: v.fiscal_year, no: v.period_no }) : "—";
    var sourceText = root.tEnum("source", v.voucher_source) + (v.source_no ? " · " + v.source_no : "");
    var lineRows = (v.lines || [])
      .map(function (line) {
        return (
          "<tr>" +
          '<td class="num">' + esc(line.line_no) + "</td>" +
          '<td><span class="mono">' + esc(line.account_code) + "</span> " + esc(line.account_name) + "</td>" +
          "<td>" + esc(line.summary || "—") + "</td>" +
          '<td class="num">' + esc(Number(line.debit) ? root.formatMoney(line.debit) : "—") + "</td>" +
          '<td class="num">' + esc(Number(line.credit) ? root.formatMoney(line.credit) : "—") + "</td>" +
          "</tr>"
        );
      })
      .join("");
    var detailHtml =
      '<div class="detail-grid">' +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colVoucherNo")) + '</span><span class="detail-value mono">' + esc(v.voucher_no || "—") + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colStatus")) + '</span><span class="detail-value"><span class="tag ' + tag + '">' + esc(root.tEnum("voucher", status)) + "</span></span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colVoucherDate")) + '</span><span class="detail-value">' + esc(root.formatDate(v.voucher_date)) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colPeriod")) + '</span><span class="detail-value">' + esc(periodText) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colSource")) + '</span><span class="detail-value">' + esc(sourceText) + "</span></div>" +
      '<div class="detail-item"><span class="detail-label">' + esc(t("colRemark")) + '</span><span class="detail-value">' + esc(v.remark || "—") + "</span></div>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      '<th class="num">' + esc(t("lineNo")) + "</th><th>" + esc(t("lineAccount")) + "</th><th>" + esc(t("lineSummary")) + "</th>" +
      '<th class="num">' + esc(t("lineDebit")) + '</th><th class="num">' + esc(t("lineCredit")) + "</th>" +
      "</tr></thead><tbody>" +
      (lineRows || '<tr><td colspan="5" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody><tfoot><tr class=\"tfoot-row\">" +
      '<td colspan="3">' + esc(t("totalRow")) + "</td>" +
      '<td class="num">' + esc(root.formatMoney(v.total_debit)) + "</td>" +
      '<td class="num">' + esc(root.formatMoney(v.total_credit)) + "</td>" +
      "</tr></tfoot></table></div>";

    var footer = [{ label: t("close"), onClick: function (h) { h.close(); } }];
    if (status === "DRAFT" && onChanged) {
      footer.push({
        label: t("editVoucher"),
        kind: "primary",
        id: "voucher-detail-edit",
        onClick: function (h) {
          h.close();
          openVoucherEditor(v.voucher_id, onChanged);
        },
      });
    }
    root.openModal({ title: t("voucherDetail"), size: "lg", body: detailHtml, footer: footer });
  }

  function accountOptionsHtml(accounts, selectedId) {
    var html = '<option value="">' + esc(t("selectAccount")) + "</option>";
    accounts.forEach(function (a) {
      var selected = String(a.account_id) === String(selectedId) ? " selected" : "";
      html += '<option value="' + esc(a.account_id) + '"' + selected + ">" + esc(a.account_code + " · " + a.account_name) + "</option>";
    });
    return html;
  }

  async function openVoucherEditor(voucherId, onDone) {
    var accounts = await fetchAccounts(true);
    var enabled = accounts.filter(function (a) { return String(a.status) === "0"; });
    var isEdit = !!voucherId;
    var voucherDate = todayStr();
    var remark = "";
    var lines = [
      { accountId: "", summary: "", debit: "", credit: "" },
      { accountId: "", summary: "", debit: "", credit: "" },
    ];
    if (isEdit) {
      var body = await api("GET", "/api/v1/erp/fin/vouchers/" + voucherId);
      var v = body.data || {};
      voucherDate = String(v.voucher_date || "").slice(0, 10) || voucherDate;
      remark = v.remark || "";
      lines = (v.lines || []).map(function (line) {
        var debit = Number(line.debit) || 0;
        var credit = Number(line.credit) || 0;
        return {
          accountId: String(line.account_id || ""),
          summary: line.summary || "",
          debit: debit > 0 ? debit.toFixed(2) : "",
          credit: credit > 0 ? credit.toFixed(2) : "",
        };
      });
      if (!lines.length) lines = [{ accountId: "", summary: "", debit: "", credit: "" }];
    }

    function lineRowHtml(line, index) {
      return (
        '<tr data-line="' + index + '">' +
        '<td class="num">' + (index + 1) + "</td>" +
        '<td class="col-account"><select class="select v-line-account">' + accountOptionsHtml(enabled, line.accountId) + "</select></td>" +
        '<td class="col-summary"><input class="input v-line-summary" placeholder="' + esc(t("lineSummary")) + '" value="' + esc(line.summary || "") + '"></td>' +
        '<td class="col-amount"><input class="input input--num v-line-debit" inputmode="decimal" placeholder="0.00" value="' + esc(line.debit || "") + '"></td>' +
        '<td class="col-amount"><input class="input input--num v-line-credit" inputmode="decimal" placeholder="0.00" value="' + esc(line.credit || "") + '"></td>' +
        '<td><button type="button" class="btn-link btn-link--danger v-line-remove" aria-label="' + esc(t("delete")) + '">×</button></td>' +
        "</tr>"
      );
    }

    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("voucherDate"), '<input class="input" type="date" id="v-date" value="' + esc(voucherDate) + '">', { required: true }) +
      fieldHtml(t("voucherRemark"), '<input class="input" id="v-remark" value="' + esc(remark) + '">') +
      "</div>" +
      '<div class="modal-subhead">' +
      '<h4 class="panel-title">' + esc(t("voucherLines")) + "</h4>" +
      '<button type="button" class="btn btn--sm" id="v-add-line">' + esc(t("addLine")) + "</button>" +
      "</div>" +
      '<div class="table-wrap"><table class="lines-table"><thead><tr>' +
      '<th class="num">' + esc(t("lineNo")) + "</th><th>" + esc(t("lineAccount")) + "</th><th>" + esc(t("lineSummary")) + "</th>" +
      '<th class="num">' + esc(t("lineDebit")) + '</th><th class="num">' + esc(t("lineCredit")) + "</th><th></th>" +
      '</tr></thead><tbody id="v-lines-body"></tbody></table></div>' +
      '<div class="voucher-totals">' +
      "<span>" + esc(t("totalDebit")) + ': <strong id="v-total-debit">0.00</strong></span>' +
      "<span>" + esc(t("totalCredit")) + ': <strong id="v-total-credit">0.00</strong></span>' +
      '<span class="tag tag--muted" id="v-balance-tag">' + esc(t("balancedNo")) + "</span>" +
      "</div>" +
      '<p class="modal-error" id="v-error"></p>';

    var modal = root.openModal({
      title: isEdit ? t("editVoucher") : t("newVoucher"),
      size: "xl",
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("saveDraft"),
          kind: "primary",
          id: "voucher-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#v-error");
            errEl.textContent = "";
            var dateVal = h.body.querySelector("#v-date").value;
            if (!dateVal) {
              errEl.textContent = t("requiredField", { field: t("voucherDate") });
              return;
            }
            var cleanLines = [];
            for (var i = 0; i < lines.length; i++) {
              var line = lines[i];
              var dv = String(line.debit || "").trim();
              var cv = String(line.credit || "").trim();
              if (!line.accountId && !dv && !cv && !String(line.summary || "").trim()) continue;
              if (!line.accountId || (!dv && !cv) || (dv && cv)) {
                errEl.textContent = t("lineNeedsAccount");
                return;
              }
              var dc = dv ? toCents(dv) : 0;
              var cc = cv ? toCents(cv) : 0;
              if (isNaN(dc) || isNaN(cc) || (dc <= 0 && cc <= 0)) {
                errEl.textContent = t("lineNeedsAccount");
                return;
              }
              cleanLines.push({
                accountId: String(line.accountId),
                summary: String(line.summary || "").trim(),
                debit: dc / 100,
                credit: cc / 100,
              });
            }
            if (cleanLines.length < 2) {
              errEl.textContent = t("lineNeedsAccount");
              return;
            }
            var totalDebit = 0;
            var totalCredit = 0;
            cleanLines.forEach(function (item) {
              totalDebit += Math.round(item.debit * 100);
              totalCredit += Math.round(item.credit * 100);
            });
            if (totalDebit !== totalCredit) {
              errEl.textContent = t("balancedNo") + " (" + (totalDebit / 100).toFixed(2) + " ≠ " + (totalCredit / 100).toFixed(2) + ")";
              return;
            }
            var payload = { voucherDate: dateVal, remark: h.body.querySelector("#v-remark").value.trim(), lines: cleanLines };
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/erp/fin/vouchers/" + voucherId, payload);
              else await api("POST", "/api/v1/erp/fin/vouchers", payload);
              root.toast(t("voucherSaved"), "success");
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

    var tbody = modal.body.querySelector("#v-lines-body");
    var debitEl = modal.body.querySelector("#v-total-debit");
    var creditEl = modal.body.querySelector("#v-total-credit");
    var tagEl = modal.body.querySelector("#v-balance-tag");

    function updateTotals() {
      var totalDebit = 0;
      var totalCredit = 0;
      var invalid = false;
      Array.prototype.forEach.call(tbody.querySelectorAll("tr"), function (tr) {
        var dv = tr.querySelector(".v-line-debit").value.trim();
        var cv = tr.querySelector(".v-line-credit").value.trim();
        if (dv) {
          var dc = toCents(dv);
          if (isNaN(dc)) invalid = true;
          else totalDebit += dc;
        }
        if (cv) {
          var cc = toCents(cv);
          if (isNaN(cc)) invalid = true;
          else totalCredit += cc;
        }
      });
      debitEl.textContent = (totalDebit / 100).toFixed(2);
      creditEl.textContent = (totalCredit / 100).toFixed(2);
      var balanced = !invalid && totalDebit > 0 && totalDebit === totalCredit;
      tagEl.className = "tag " + (balanced ? "tag--ok" : "tag--danger");
      tagEl.textContent = balanced ? t("balancedOk") : t("balancedNo");
    }

    function bindLineRows() {
      Array.prototype.forEach.call(tbody.querySelectorAll("tr"), function (tr, index) {
        var sel = tr.querySelector(".v-line-account");
        var sum = tr.querySelector(".v-line-summary");
        var deb = tr.querySelector(".v-line-debit");
        var cre = tr.querySelector(".v-line-credit");
        sel.addEventListener("change", function () {
          lines[index].accountId = sel.value;
        });
        sum.addEventListener("input", function () {
          lines[index].summary = sum.value;
        });
        deb.addEventListener("input", function () {
          lines[index].debit = deb.value;
          if (deb.value.trim() !== "") {
            cre.value = "";
            lines[index].credit = "";
          }
          updateTotals();
        });
        cre.addEventListener("input", function () {
          lines[index].credit = cre.value;
          if (cre.value.trim() !== "") {
            deb.value = "";
            lines[index].debit = "";
          }
          updateTotals();
        });
        tr.querySelector(".v-line-remove").addEventListener("click", function () {
          if (lines.length <= 1) {
            lines[0] = { accountId: "", summary: "", debit: "", credit: "" };
          } else {
            lines.splice(index, 1);
          }
          renderLines();
          if (lines.length < 2) addLine();
        });
      });
    }

    function renderLines() {
      tbody.innerHTML = lines.map(lineRowHtml).join("");
      bindLineRows();
      updateTotals();
    }

    function addLine() {
      lines.push({ accountId: "", summary: "", debit: "", credit: "" });
      renderLines();
    }

    modal.body.querySelector("#v-add-line").addEventListener("click", addLine);
    renderLines();
  }

  // ==================== 收付款单 ====================
  async function renderReceipts(container) {
    var query =
      "?page=" + receiptState.page + "&pageSize=10" +
      "&keyword=" + encodeURIComponent(receiptState.keyword) +
      "&direction=" + encodeURIComponent(receiptState.direction);
    var body = await api("GET", "/api/v1/erp/fin/receipts" + query);
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pageSize = Number(data.page_size) || 10;
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (items.length === 0 && total > 0 && receiptState.page > 1) {
      receiptState.page = 1;
      return renderReceipts(container);
    }
    var reload = function () { return renderReceipts(container); };

    var rows = items
      .map(function (r) {
        var status = String(r.status || "");
        var statusCls = RECEIPT_TAG[status] || "tag--muted";
        var dir = String(r.direction || "").trim();
        var dirCls = dir === "AR" ? "tag--info" : "tag--warn";
        return (
          "<tr>" +
          '<td class="mono">' + esc(r.receipt_no) + "</td>" +
          '<td><span class="tag ' + dirCls + '">' + esc(root.tEnum("direction", dir)) + "</span></td>" +
          "<td>" + esc(r.payer_name || "—") + "</td>" +
          '<td class="num">' + esc(root.formatMoney(r.amount)) + "</td>" +
          "<td>" + esc(root.tEnum("receiptType", r.receipt_type)) + "</td>" +
          '<td class="num">' + esc(root.formatDate(r.receipt_date)) + "</td>" +
          '<td class="mono">' + esc(r.voucher_no || "—") + "</td>" +
          '<td><span class="tag ' + statusCls + '">' + esc(root.tEnum("receipt", status)) + "</span></td>" +
          "</tr>"
        );
      })
      .join("");

    var dirOptions = [
      { value: "", label: t("allDirections") },
      { value: "AR", label: root.tEnum("direction", "AR") },
      { value: "AP", label: root.tEnum("direction", "AP") },
    ];
    container.innerHTML =
      pageHead(t("receiptsTitle"), t("receiptsDesc"), '<button type="button" class="btn btn--primary" id="btn-new-receipt">' + esc(t("newReceipt")) + "</button>") +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="receipt-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(receiptState.keyword) + '">' +
      selectHtml("receipt-direction", dirOptions, receiptState.direction) +
      '<button type="button" class="btn" id="btn-receipt-search">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="btn-receipt-reset">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colReceiptNo")) + "</th><th>" + esc(t("colDirection")) + "</th><th>" + esc(t("colPayer")) + "</th>" +
      '<th class="num">' + esc(t("colAmount")) + "</th><th>" + esc(t("colReceiptType")) + "</th><th>" + esc(t("colReceiptDate")) + "</th>" +
      "<th>" + esc(t("colVoucherNo")) + "</th><th>" + esc(t("colStatus")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      '<div class="pager">' +
      '<span>' + esc(t("totalRecords", { n: total })) + "</span>" +
      '<div class="pager-group">' +
      '<button type="button" class="btn btn--sm" id="receipt-prev"' + (receiptState.page <= 1 ? " disabled" : "") + ">" + esc(t("prev")) + "</button>" +
      "<span>" + esc(t("pageInfo", { page: receiptState.page, pages: pages })) + "</span>" +
      '<button type="button" class="btn btn--sm" id="receipt-next"' + (receiptState.page >= pages ? " disabled" : "") + ">" + esc(t("next")) + "</button>" +
      "</div></div></section>";

    var searchInput = container.querySelector("#receipt-search");
    var doSearch = function () {
      receiptState.keyword = searchInput.value.trim();
      receiptState.direction = container.querySelector("#receipt-direction").value;
      receiptState.page = 1;
      reload();
    };
    container.querySelector("#btn-receipt-search").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) {
      if (event.key === "Enter") doSearch();
    });
    container.querySelector("#btn-receipt-reset").addEventListener("click", function () {
      receiptState.keyword = "";
      receiptState.direction = "";
      receiptState.page = 1;
      reload();
    });
    container.querySelector("#receipt-prev").addEventListener("click", function () {
      if (receiptState.page > 1) {
        receiptState.page -= 1;
        reload();
      }
    });
    container.querySelector("#receipt-next").addEventListener("click", function () {
      if (receiptState.page < pages) {
        receiptState.page += 1;
        reload();
      }
    });
    container.querySelector("#btn-new-receipt").addEventListener("click", function () {
      openReceiptModal(reload);
    });
  }

  async function openReceiptModal(onDone) {
    var results = await Promise.all([
      api("GET", "/api/v1/generic/bd_client?page=1&pageSize=200").catch(function () { return null; }),
      api("GET", "/api/v1/generic/bd_vendor?page=1&pageSize=200").catch(function () { return null; }),
    ]);
    var clients = results[0] && results[0].data && Array.isArray(results[0].data.items) ? results[0].data.items : [];
    var vendors = results[1] && results[1].data && Array.isArray(results[1].data.items) ? results[1].data.items : [];

    var clientOptions = [{ value: "", label: t("selectClient") }].concat(
      clients.map(function (c) {
        return { value: c.client_id, label: (c.client_code ? c.client_code + " · " : "") + (c.client_name || c.client_id) };
      })
    );
    var vendorOptions = [{ value: "", label: t("formVendor") }].concat(
      vendors.map(function (v) {
        return { value: v.vendor_id, label: (v.vendor_code ? v.vendor_code + " · " : "") + (v.vendor_name || v.vendor_id) };
      })
    );
    var dirOptions = [
      { value: "AR", label: t("dirAR") },
      { value: "AP", label: t("dirAP") },
    ];
    var typeOptions = [
      { value: "BANK", label: t("typeBank") },
      { value: "CASH", label: t("typeCash") },
    ];

    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formDirection"), selectHtml("r-direction", dirOptions, "AR"), { required: true }) +
      fieldHtml(t("formReceiptType"), selectHtml("r-type", typeOptions, "BANK")) +
      '<div class="field-row" id="r-client-field">' +
      '<span class="field-label">' + esc(t("formClient")) + '<span class="req">*</span></span>' +
      selectHtml("r-client", clientOptions, "") +
      "</div>" +
      '<div class="field-row" id="r-vendor-field" hidden>' +
      '<span class="field-label">' + esc(t("formVendor")) + "</span>" +
      selectHtml("r-vendor", vendorOptions, "") +
      "</div>" +
      fieldHtml(t("formPayerName"), '<input class="input" id="r-payer" placeholder="' + esc(t("payerPlaceholder")) + '">', { full: true, hint: t("payerPlaceholder") }) +
      fieldHtml(t("formAmount"), '<input class="input input--num" id="r-amount" inputmode="decimal" placeholder="0.00">', { required: true }) +
      fieldHtml(t("formDate"), '<input class="input" type="date" id="r-date" value="' + esc(todayStr()) + '">', { required: true }) +
      fieldHtml(t("formRemark"), '<input class="input" id="r-remark">', { full: true }) +
      '<label class="checkbox-line field-row--full"><input type="checkbox" id="r-autopost" checked><span>' + esc(t("autoPostLabel")) + "</span></label>" +
      '</div><p class="modal-error" id="r-error"></p>';

    var modal = root.openModal({
      title: t("newReceipt"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "receipt-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#r-error");
            errEl.textContent = "";
            var direction = h.body.querySelector("#r-direction").value;
            var clientId = h.body.querySelector("#r-client").value;
            var vendorId = h.body.querySelector("#r-vendor").value;
            var payerName = h.body.querySelector("#r-payer").value.trim();
            var amountText = h.body.querySelector("#r-amount").value.trim();
            var receiptDate = h.body.querySelector("#r-date").value;
            if (direction === "AR" && !clientId) {
              errEl.textContent = t("requiredField", { field: t("formClient") });
              return;
            }
            if (direction === "AP" && !vendorId && !payerName) {
              errEl.textContent = t("requiredField", { field: t("formPayerName") });
              return;
            }
            var cents = toCents(amountText);
            if (isNaN(cents) || cents <= 0) {
              errEl.textContent = t("requiredField", { field: t("formAmount") });
              return;
            }
            if (!receiptDate) {
              errEl.textContent = t("requiredField", { field: t("formDate") });
              return;
            }
            var payload = {
              direction: direction,
              payerName: payerName,
              amount: (cents / 100).toFixed(2),
              receiptDate: receiptDate,
              receiptType: h.body.querySelector("#r-type").value,
              remark: h.body.querySelector("#r-remark").value.trim(),
              autoPost: h.body.querySelector("#r-autopost").checked,
            };
            if (clientId) payload.clientId = clientId;
            if (vendorId) payload.vendorId = vendorId;
            btn.disabled = true;
            try {
              var result = await api("POST", "/api/v1/erp/fin/receipts", payload);
              var created = result.data || {};
              var voucherNo = created.voucherNo || created.voucher_no || "";
              root.toast(voucherNo ? t("receiptSaved", { no: voucherNo }) : t("receiptSavedNoVoucher"), "success");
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

    var dirSelect = modal.body.querySelector("#r-direction");
    var clientField = modal.body.querySelector("#r-client-field");
    var vendorField = modal.body.querySelector("#r-vendor-field");
    dirSelect.addEventListener("change", function () {
      var isAR = dirSelect.value === "AR";
      clientField.hidden = !isAR;
      vendorField.hidden = isAR;
    });
  }

  // ==================== 试算平衡 ====================
  async function renderTrialBalance(container) {
    await fetchPeriods();
    var reload = function () { return renderTrialBalance(container); };
    var body = await api(
      "GET",
      "/api/v1/erp/fin/trial-balance?fiscalYear=" + periodState.fiscalYear + "&periodNo=" + periodState.periodNo
    );
    var data = body.data || {};
    var rowsData = Array.isArray(data.rows) ? data.rows : [];
    var totals = data.totals || {};
    var rows = rowsData
      .map(function (r) {
        return (
          "<tr>" +
          '<td class="mono">' + esc(r.accountCode) + "</td>" +
          "<td>" + esc(r.accountName) + "</td>" +
          '<td class="num">' + esc(root.formatMoney(r.openingDebit)) + "</td>" +
          '<td class="num">' + esc(root.formatMoney(r.openingCredit)) + "</td>" +
          '<td class="num">' + esc(root.formatMoney(r.periodDebit)) + "</td>" +
          '<td class="num">' + esc(root.formatMoney(r.periodCredit)) + "</td>" +
          '<td class="num">' + esc(root.formatMoney(r.closingDebit)) + "</td>" +
          '<td class="num">' + esc(root.formatMoney(r.closingCredit)) + "</td>" +
          "</tr>"
        );
      })
      .join("");
    var banner = data.balanced
      ? '<div class="banner banner--ok" id="trial-banner">' + esc(t("trialBalanced")) + "</div>"
      : '<div class="banner banner--danger" id="trial-banner">' + esc(t("trialUnbalanced")) + "</div>";

    container.innerHTML =
      pageHead(t("trialTitle"), t("trialDesc")) +
      banner +
      '<section class="panel">' +
      periodToolbarHtml() +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colAccountCode")) + "</th><th>" + esc(t("colAccountName")) + "</th>" +
      '<th class="num">' + esc(t("colOpeningDebit")) + '</th><th class="num">' + esc(t("colOpeningCredit")) + "</th>" +
      '<th class="num">' + esc(t("colPeriodDebit")) + '</th><th class="num">' + esc(t("colPeriodCredit")) + "</th>" +
      '<th class="num">' + esc(t("colClosingDebit")) + '</th><th class="num">' + esc(t("colClosingCredit")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") +
      '</tbody><tfoot><tr class="tfoot-row">' +
      '<td colspan="2">' + esc(t("totalRow")) + "</td>" +
      '<td class="num">' + esc(root.formatMoney(totals.openingDebit)) + "</td>" +
      '<td class="num">' + esc(root.formatMoney(totals.openingCredit)) + "</td>" +
      '<td class="num">' + esc(root.formatMoney(totals.periodDebit)) + "</td>" +
      '<td class="num">' + esc(root.formatMoney(totals.periodCredit)) + "</td>" +
      '<td class="num">' + esc(root.formatMoney(totals.closingDebit)) + "</td>" +
      '<td class="num">' + esc(root.formatMoney(totals.closingCredit)) + "</td>" +
      "</tr></tfoot></table></div></section>";
    bindPeriodSelect(container, reload);
  }

  // ==================== 资产负债表 ====================
  function reportRowHtml(code, name, amount, extraClass) {
    return (
      '<div class="report-row' + (extraClass ? " " + extraClass : "") + '">' +
      '<span class="report-name">' + (code ? '<span class="report-code">' + esc(code) + "</span>" : "") + esc(name) + "</span>" +
      '<span class="report-amount">' + esc(root.formatMoney(amount)) + "</span>" +
      "</div>"
    );
  }

  function reportRowsHtml(rows) {
    if (!rows || !rows.length) {
      return '<div class="report-row"><span class="cell-null">' + esc(t("noData")) + "</span></div>";
    }
    return rows
      .map(function (r) {
        return reportRowHtml(r.accountCode, r.accountName, r.amount);
      })
      .join("");
  }

  function reportTotalHtml(label, amount) {
    return '<div class="report-total"><span>' + esc(label) + "</span><strong>" + esc(root.formatMoney(amount)) + "</strong></div>";
  }

  async function renderBalanceSheet(container) {
    await fetchPeriods();
    var reload = function () { return renderBalanceSheet(container); };
    var body = await api(
      "GET",
      "/api/v1/erp/fin/balance-sheet?fiscalYear=" + periodState.fiscalYear + "&periodNo=" + periodState.periodNo
    );
    var data = body.data || {};
    var assets = data.assets || { rows: [], total: "0.00" };
    var liabilities = data.liabilities || { rows: [], total: "0.00" };
    var equity = data.equity || { rows: [], total: "0.00", currentProfit: "0.00" };
    var equityCents = Math.round(Number(equity.total) * 100) + Math.round(Number(equity.currentProfit) * 100);
    var equityTotal = (equityCents / 100).toFixed(2);
    var banner = data.balanced
      ? '<div class="banner banner--ok" id="balance-banner">' + esc(t("bsBalancedOk")) + "</div>"
      : '<div class="banner banner--danger" id="balance-banner">' + esc(t("bsBalancedNo", { diff: root.formatMoney(data.difference || 0) })) + "</div>";

    container.innerHTML =
      pageHead(t("bsTitle"), t("bsDesc")) +
      banner +
      '<section class="panel">' +
      periodToolbarHtml() +
      '<div class="report-wrap">' +
      '<div class="report-grid">' +
      '<section class="panel">' +
      '<div class="panel-head"><h2 class="panel-title">' + esc(t("bsAssets")) + "</h2></div>" +
      reportRowsHtml(assets.rows) +
      reportTotalHtml(t("bsTotalAssets"), assets.total) +
      "</section>" +
      '<div class="report-col">' +
      '<section class="panel">' +
      '<div class="panel-head"><h2 class="panel-title">' + esc(t("bsLiabilities")) + "</h2></div>" +
      reportRowsHtml(liabilities.rows) +
      reportTotalHtml(t("bsTotalLiab"), liabilities.total) +
      "</section>" +
      '<section class="panel">' +
      '<div class="panel-head"><h2 class="panel-title">' + esc(t("bsEquity")) + "</h2></div>" +
      reportRowsHtml(equity.rows) +
      reportRowHtml("", t("bsCurrentProfit"), equity.currentProfit) +
      reportTotalHtml(t("bsTotalEquity"), equityTotal) +
      "</section>" +
      reportTotalHtml(t("bsTotalLiabEquity"), data.liabilitiesAndEquityTotal) +
      "</div>" +
      "</div></div></section>";
    bindPeriodSelect(container, reload);
  }

  // ==================== 利润表 ====================
  async function renderIncomeStatement(container) {
    await fetchPeriods();
    var reload = function () { return renderIncomeStatement(container); };
    var body = await api(
      "GET",
      "/api/v1/erp/fin/income-statement?fiscalYear=" + periodState.fiscalYear + "&periodNo=" + periodState.periodNo
    );
    var data = body.data || {};
    var revenue = data.revenue || { rows: [], total: "0.00" };
    var expenses = data.expenses || { rows: [], total: "0.00" };

    container.innerHTML =
      pageHead(t("isTitle"), t("isDesc")) +
      '<section class="panel">' +
      periodToolbarHtml() +
      '<div class="panel-head"><h2 class="panel-title">' + esc(t("isRevenue")) + "</h2></div>" +
      reportRowsHtml(revenue.rows) +
      reportTotalHtml(t("isTotalRevenue"), revenue.total) +
      '<div class="panel-head"><h2 class="panel-title">' + esc(t("isExpenses")) + "</h2></div>" +
      reportRowsHtml(expenses.rows) +
      reportTotalHtml(t("isTotalExpenses"), expenses.total) +
      '<div class="report-total report-total--profit" id="net-profit"><span>' + esc(t("isNetProfit")) + "</span><strong>" + esc(root.formatMoney(data.netProfit)) + "</strong></div>" +
      "</section>";
    bindPeriodSelect(container, reload);
  }

  root.registerPage("fin/accounts", renderAccounts);
  root.registerPage("fin/vouchers", renderVouchers);
  root.registerPage("fin/receipts", renderReceipts);
  root.registerPage("fin/trial-balance", renderTrialBalance);
  root.registerPage("fin/balance-sheet", renderBalanceSheet);
  root.registerPage("fin/income-statement", renderIncomeStatement);
})();
