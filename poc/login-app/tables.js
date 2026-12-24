(function () {
  "use strict";

  // hede_ERP 元数据驱动的数据表浏览器：
  // - system/tables：列出 PostgreSQL 全部业务表（/api/v1/meta/tables），支持搜索与模块筛选；
  // - system/tables/<table> 与 generic/<table>：分页查看记录（/api/v1/generic/<table>），按元数据生成新增/编辑表单，软删除。
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;

  var listState = { keyword: "", module: "all" };
  var tableState = { page: 1, pageSize: 20, keyword: "", sortBy: "", sortDir: "desc" };
  var PREF_KEY = "hede_erp_table_prefs_v1";

  function loadPrefs() {
    try {
      var raw = window.localStorage.getItem(PREF_KEY);
      var parsed = raw ? JSON.parse(raw) : {};
      return parsed && typeof parsed === "object" ? parsed : {};
    } catch (error) {
      return {};
    }
  }

  function savePrefs(prefs) {
    try {
      window.localStorage.setItem(PREF_KEY, JSON.stringify(prefs));
    } catch (error) {
      // ignore storage quota / private mode errors
    }
  }

  (function restorePageSize() {
    var prefs = loadPrefs();
    var size = Number(prefs.pageSize);
    if (size === 20 || size === 50 || size === 100) tableState.pageSize = size;
  })();

  function csvCell(value) {
    if (value === null || value === undefined) return "";
    var text = typeof value === "object" ? JSON.stringify(value) : String(value);
    // 防止 Excel 公式注入：危险前缀加单引号
    if (/^[=+\-@\t\r]/.test(text)) text = "'" + text;
    return '"' + text.replace(/"/g, '""') + '"';
  }

  var SKIP_FORM_COLUMNS = {
    create_time: true,
    update_time: true,
    create_by: true,
    update_by: true,
    del_flag: true,
  };

  function pageHead(titleHtml, desc, actionsHtml) {
    return (
      '<div class="page-head"><div><h1>' + titleHtml + "</h1><p>" + esc(desc) + "</p></div>" +
      (actionsHtml ? '<div class="page-head-actions">' + actionsHtml + "</div>" : "") +
      "</div>"
    );
  }

  // ==================== 数据表列表 ====================
  async function renderTableIndex(container) {
    var body = await api("GET", "/api/v1/meta/tables");
    var tables = Array.isArray(body.data) ? body.data : [];

    var modules = [];
    var seen = {};
    tables.forEach(function (item) {
      if (!seen[item.module]) {
        seen[item.module] = { value: item.module, label: item.moduleLabel || item.module, count: 0 };
        modules.push(seen[item.module]);
      }
      seen[item.module].count += 1;
    });

    var moduleOptions = [{ value: "all", label: t("allModules") }].concat(
      modules.map(function (m) {
        return { value: m.value, label: m.label + " (" + m.count + ")" };
      })
    );

    container.innerHTML =
      pageHead(esc(t("tablesTitle")), t("tablesDesc")) +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="tables-search" placeholder="' + esc(t("searchTablePlaceholder")) + '" value="' + esc(listState.keyword) + '">' +
      '<select class="select" id="tables-module">' +
      moduleOptions
        .map(function (o) {
          return '<option value="' + esc(o.value) + '"' + (o.value === listState.module ? " selected" : "") + ">" + esc(o.label) + "</option>";
        })
        .join("") +
      "</select>" +
      "</div>" +
      '<span class="panel-note" id="tables-count"></span>' +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colTableName")) + "</th><th>" + esc(t("colTableLabel")) + "</th><th>" + esc(t("colModule")) + "</th>" +
      '<th class="num">' + esc(t("colEstimatedRows")) + "</th><th>" + esc(t("actions")) + "</th>" +
      '</tr></thead><tbody id="tables-body"></tbody></table></div>' +
      "</section>";

    var tbody = container.querySelector("#tables-body");
    var countEl = container.querySelector("#tables-count");

    function paint() {
      var keyword = listState.keyword.trim().toLowerCase();
      var filtered = tables.filter(function (item) {
        if (listState.module !== "all" && item.module !== listState.module) return false;
        if (!keyword) return true;
        return (
          String(item.table || "").toLowerCase().indexOf(keyword) >= 0 ||
          String(item.label || "").toLowerCase().indexOf(keyword) >= 0 ||
          String(item.moduleLabel || "").toLowerCase().indexOf(keyword) >= 0
        );
      });
      countEl.textContent = t("tableCount", { n: filtered.length });
      if (!filtered.length) {
        tbody.innerHTML = '<tr><td colspan="5" class="empty">' + esc(t("noTablesFound")) + "</td></tr>";
        return;
      }
      tbody.innerHTML = filtered
        .map(function (item) {
          return (
            "<tr>" +
            '<td class="mono">' + esc(item.table) + "</td>" +
            "<td>" + esc(item.label || "—") + "</td>" +
            '<td><span class="tag tag--muted">' + esc(item.moduleLabel || item.module || "—") + "</span></td>" +
            '<td class="num">' + esc(item.estimatedRows === null || item.estimatedRows === undefined ? "—" : item.estimatedRows) + "</td>" +
            '<td><button type="button" class="btn-link" data-open="' + esc(item.table) + '">' + esc(t("openTable")) + "</button></td>" +
            "</tr>"
          );
        })
        .join("");
      Array.prototype.forEach.call(tbody.querySelectorAll("[data-open]"), function (button) {
        button.addEventListener("click", function () {
          root.navigate("/system/tables/" + encodeURIComponent(button.getAttribute("data-open")));
        });
      });
    }

    var searchInput = container.querySelector("#tables-search");
    searchInput.addEventListener("input", function () {
      listState.keyword = searchInput.value;
      paint();
    });
    container.querySelector("#tables-module").addEventListener("change", function (event) {
      listState.module = event.target.value;
      paint();
    });
    paint();
  }

  // ==================== 单表记录浏览 ====================
  function cellHtml(value) {
    if (value === null || value === undefined) return '<span class="cell-null">—</span>';
    if (typeof value === "object") {
      var json = JSON.stringify(value);
      return '<span class="cell-clip" title="' + esc(json) + '">' + esc(json) + "</span>";
    }
    var text = String(value);
    if (text === "") return '<span class="cell-null">—</span>';
    var shown = text;
    if (/^\d{4}-\d{2}-\d{2}T/.test(text)) {
      try {
        shown = i18n.formatDateTime(text);
      } catch (error) {
        shown = text;
      }
    }
    return '<span class="cell-clip" title="' + esc(text) + '">' + esc(shown) + "</span>";
  }

  function visibleColumns(meta, rows, tableName) {
    var cols = (meta.columns || []).filter(function (c) { return c.name !== "del_flag"; });
    var prefs = loadPrefs();
    var saved = prefs.columns && prefs.columns[tableName];
    if (Array.isArray(saved) && saved.length) {
      var picked = cols.filter(function (c) { return saved.indexOf(c.name) >= 0 || c.isPk; });
      if (picked.length) return picked;
    }
    var active = cols.filter(function (c) {
      if (c.isPk) return true;
      return rows.some(function (row) {
        return row[c.name] !== null && row[c.name] !== undefined && row[c.name] !== "";
      });
    });
    if (!active.length) return cols.slice(0, 6);
    var limit = 12;
    if (active.length > limit) {
      var pkCols = active.filter(function (c) { return c.isPk; });
      var others = active.filter(function (c) { return !c.isPk; });
      active = pkCols.concat(others.slice(0, Math.max(1, limit - pkCols.length)));
    }
    return active;
  }

  function valueToInput(value) {
    if (value === null || value === undefined) return "";
    if (typeof value === "boolean") return value ? "true" : "false";
    if (typeof value === "object") return JSON.stringify(value);
    return String(value);
  }

  function openRecordModal(meta, singlePk, row, onDone) {
    var isEdit = !!row;
    var columns = (meta.columns || []).filter(function (c) {
      if (!c.writable) return false;
      if (SKIP_FORM_COLUMNS[c.name]) return false;
      if (isEdit && c.isPk) return false;
      return true;
    });
    if (!columns.length) {
      root.toast(t("noPrimaryKey"), "error");
      return;
    }

    var fields = columns
      .map(function (col) {
        var id = "gf-" + col.name;
        var value = isEdit ? valueToInput(row[col.name]) : "";
        var required = !col.nullable && !col.hasDefault && !col.isPk;
        var hint = "";
        var placeholder = "";
        if (col.udt === "bool") {
          hint = "";
        } else if (!isEdit && col.isPk) {
          hint = t("pkAutoHint");
        } else if (col.nullable) {
          placeholder = t("formNullHint");
        }
        var wide = /remark|desc|note|content|address/i.test(col.name) && col.udt !== "bool";
        var control;
        if (col.udt === "bool") {
          control =
            '<select class="select" id="' + esc(id) + '">' +
            '<option value=""' + (value === "" ? " selected" : "") + ">" + esc(t("formNullHint")) + "</option>" +
            '<option value="true"' + (value === "true" ? " selected" : "") + ">true</option>" +
            '<option value="false"' + (value === "false" ? " selected" : "") + ">false</option>" +
            "</select>";
        } else if (wide) {
          control = '<textarea class="textarea" id="' + esc(id) + '" placeholder="' + esc(placeholder) + '">' + esc(value) + "</textarea>";
        } else {
          control = '<input class="input" id="' + esc(id) + '" value="' + esc(value) + '" placeholder="' + esc(placeholder) + '">';
        }
        return (
          '<label class="field-row' + (wide ? " field-row--full" : "") + '">' +
          '<span class="field-label">' + esc(col.label || col.name) + (required ? '<span class="req">*</span>' : "") +
          ' <span class="field-hint mono">' + esc(col.name) + "</span></span>" +
          control +
          (hint ? '<span class="field-hint">' + esc(hint) + "</span>" : "") +
          "</label>"
        );
      })
      .join("");

    var title = isEdit
      ? t("editRecordTitle", { table: meta.label || meta.table })
      : t("newRecordTitle", { table: meta.label || meta.table });
    var bodyHtml =
      '<div class="form-grid">' + fields + "</div>" +
      '<p class="modal-error" id="gf-error"></p>';

    root.openModal({
      title: title,
      size: "lg",
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "gf-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#gf-error");
            errEl.textContent = "";
            var payload = {};
            for (var i = 0; i < columns.length; i++) {
              var col = columns[i];
              var input = h.body.querySelector('[id="gf-' + col.name + '"]');
              var raw = input ? String(input.value).trim() : "";
              var required = !col.nullable && !col.hasDefault && !col.isPk;
              if (raw === "") {
                if (required) {
                  errEl.textContent = t("requiredField", { field: col.label || col.name });
                  return;
                }
                if (isEdit) {
                  if (col.nullable) payload[col.name] = null;
                  else if (!col.hasDefault) {
                    errEl.textContent = t("requiredField", { field: col.label || col.name });
                    return;
                  }
                  continue;
                }
                // 新增时留空：
                // - 自动生成主键 / 可空列 / 有默认值的列都交给数据库默认值
                continue;
              }
              if (col.udt === "bool") payload[col.name] = raw === "true";
              else payload[col.name] = raw;
            }
            btn.disabled = true;
            try {
              if (isEdit) {
                await api("PUT", "/api/v1/generic/" + encodeURIComponent(meta.table) + "/" + encodeURIComponent(String(row[singlePk])), payload);
              } else {
                await api("POST", "/api/v1/generic/" + encodeURIComponent(meta.table), payload);
              }
              root.toast(t("recordSaved"), "success");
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

  function openColumnsModal(meta, tableName, currentCols, onDone) {
    var allCols = (meta.columns || []).filter(function (c) { return c.name !== "del_flag"; });
    var picked = {};
    currentCols.forEach(function (c) { picked[c.name] = true; });
    var listHtml = allCols.map(function (c) {
      var locked = c.isPk ? " disabled" : "";
      return (
        '<label class="check-row"><input type="checkbox" class="col-toggle" value="' + esc(c.name) + '"' +
        (picked[c.name] || c.isPk ? " checked" : "") + locked + ">" +
        "<span>" + esc(c.label || c.name) + ' <span class="field-hint mono">' + esc(c.name) + "</span></span></label>"
      );
    }).join("");
    root.openModal({
      title: t("columns") + " · " + (meta.label || meta.table),
      size: "md",
      body: '<div class="check-list">' + listHtml + "</div>",
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("resetColumns"),
          onClick: function (h) {
            var prefs = loadPrefs();
            if (prefs.columns) delete prefs.columns[tableName];
            savePrefs(prefs);
            h.close();
            onDone();
          },
        },
        {
          label: t("save"),
          kind: "primary",
          onClick: function (h) {
            var names = [];
            Array.prototype.forEach.call(h.body.querySelectorAll(".col-toggle:checked"), function (input) {
              names.push(input.value);
            });
            var prefs = loadPrefs();
            prefs.columns = prefs.columns || {};
            prefs.columns[tableName] = names;
            savePrefs(prefs);
            h.close();
            onDone();
          },
        },
      ],
    });
  }

  async function exportCsv(tableName, meta, cols) {
    var allRows = [];
    var page = 1;
    var total = Infinity;
    var queryBase =
      "?pageSize=200&keyword=" + encodeURIComponent(tableState.keyword || "") +
      (tableState.sortBy
        ? "&orderBy=" + encodeURIComponent(tableState.sortBy) + "&orderDir=" + encodeURIComponent(tableState.sortDir)
        : "");
    while (page <= 25 && allRows.length < total) {
      var body = await api("GET", "/api/v1/generic/" + encodeURIComponent(tableName) + queryBase + "&page=" + page);
      var data = body.data || {};
      var rows = Array.isArray(data.items) ? data.items : [];
      total = Number(data.total) || rows.length;
      if (!rows.length) break;
      allRows = allRows.concat(rows);
      if (rows.length < 200) break;
      page += 1;
    }
    if (!allRows.length) {
      root.toast(t("exportEmpty"), "error");
      return;
    }
    var lines = [cols.map(function (c) { return csvCell(c.label || c.name); }).join(",")];
    allRows.forEach(function (row) {
      lines.push(cols.map(function (c) { return csvCell(row[c.name]); }).join(","));
    });
    var blob = new Blob(["\ufeff" + lines.join("\r\n")], { type: "text/csv;charset=utf-8" });
    var url = URL.createObjectURL(blob);
    var link = document.createElement("a");
    link.href = url;
    link.download = (meta.table || tableName) + "-" + new Date().toISOString().slice(0, 10) + ".csv";
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    URL.revokeObjectURL(url);
    root.toast(t("exportDone", { n: allRows.length }), "success");
  }

  async function renderTable(container, route, componentTable) {
    var tableName = route && route.subPath ? route.subPath : componentTable;
    var showBack = !componentTable;
    var metaBody = await api("GET", "/api/v1/meta/tables/" + encodeURIComponent(tableName));
    var meta = metaBody.data || { table: tableName, columns: [], primaryKey: [], label: tableName };
    var singlePk = Array.isArray(meta.primaryKey) && meta.primaryKey.length === 1 ? meta.primaryKey[0] : null;

    var query =
      "?page=" + tableState.page + "&pageSize=" + tableState.pageSize +
      (tableState.keyword ? "&keyword=" + encodeURIComponent(tableState.keyword) : "") +
      (tableState.sortBy
        ? "&orderBy=" + encodeURIComponent(tableState.sortBy) + "&orderDir=" + encodeURIComponent(tableState.sortDir)
        : "");
    var listBody = await api("GET", "/api/v1/generic/" + encodeURIComponent(tableName) + query);
    var data = listBody.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pageSize = Number(data.page_size) || tableState.pageSize;
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (items.length === 0 && total > 0 && tableState.page > 1) {
      tableState.page = 1;
      return renderTable(container, route, componentTable);
    }
    var reload = function () { return renderTable(container, route, componentTable); };

    var cols = visibleColumns(meta, items, tableName);
    var sortArrow = function (name) {
      if (tableState.sortBy !== name) return "";
      return tableState.sortDir === "asc" ? " ▲" : " ▼";
    };
    var selectTh = singlePk
      ? '<th class="select-cell"><input type="checkbox" id="table-select-all" aria-label="' + esc(t("selectAll")) + '"></th>'
      : "";
    var headCols = selectTh + cols.map(function (c) {
      return '<th class="sortable" data-sort="' + esc(c.name) + '" title="' + esc(c.name) + '">' +
        esc(c.label || c.name) + sortArrow(c.name) + "</th>";
    }).join("");
    var rowsHtml = items
      .map(function (row) {
        var cells = cols
          .map(function (c) {
            return "<td>" + cellHtml(row[c.name]) + "</td>";
          })
          .join("");
        var actions = "";
        var selectTd = "";
        if (singlePk) {
          var id = row[singlePk];
          selectTd = '<td class="select-cell"><input type="checkbox" class="table-row-check" data-id="' + esc(id) + '"></td>';
          actions =
            '<td class="actions-cell">' +
            '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(id) + '">' + esc(t("editRecord")) + "</button>" +
            '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(id) + '">' + esc(t("deleteRecord")) + "</button>" +
            "</td>";
        }
        return "<tr>" + selectTd + cells + actions + "</tr>";
      })
      .join("");
    var colCount = cols.length + (singlePk ? 2 : 0);
    if (!rowsHtml) {
      rowsHtml = '<tr><td colspan="' + colCount + '" class="empty">' + esc(t("noData")) + "</td></tr>";
    }

    var actionsHtml = "";
    if (showBack) {
      actionsHtml += '<button type="button" class="btn" id="table-back">' + esc(t("tableBack")) + "</button>";
    }
    actionsHtml += '<button type="button" class="btn" id="btn-export-csv">' + esc(t("exportCsv")) + "</button>";
    actionsHtml += '<button type="button" class="btn" id="btn-columns">' + esc(t("columns")) + "</button>";
    actionsHtml += '<button type="button" class="btn btn--primary" id="btn-add-record">' + esc(t("addRecord")) + "</button>";

    var titleHtml =
      esc(meta.label || meta.table) +
      ' <span class="panel-note mono">' + esc(meta.table) + "</span>";

    var sizeOptions = [20, 50, 100].map(function (n) {
      return '<option value="' + n + '"' + (tableState.pageSize === n ? " selected" : "") + ">" + n + "</option>";
    }).join("");

    container.innerHTML =
      pageHead(titleHtml, t("tableRowsNote", { total: total }), actionsHtml) +
      (!singlePk ? '<div class="banner banner--info">' + esc(t("noPrimaryKey")) + "</div>" : "") +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="table-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(tableState.keyword) + '">' +
      '<button type="button" class="btn" id="table-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="table-reset-btn">' + esc(t("reset")) + "</button>" +
      (singlePk ? '<button type="button" class="btn btn-link--danger" id="btn-batch-delete" disabled>' + esc(t("batchDelete")) + "</button>" : "") +
      "</div>" +
      '<div class="toolbar-group">' +
      '<label class="panel-note">' + esc(t("pageSize")) + ' <select class="select select--sm" id="table-page-size">' + sizeOptions + "</select></label>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' + headCols + (singlePk ? "<th>" + esc(t("actions")) + "</th>" : "") +
      "</tr></thead><tbody>" + rowsHtml + "</tbody></table></div>" +
      '<div class="pager">' +
      '<span>' + esc(t("tableRowsNote", { total: total })) + "</span>" +
      '<div class="pager-group">' +
      '<button type="button" class="btn btn--sm" id="table-prev"' + (tableState.page <= 1 ? " disabled" : "") + ">" + esc(t("prev")) + "</button>" +
      "<span>" + esc(t("pageInfo", { page: tableState.page, pages: pages })) + "</span>" +
      '<button type="button" class="btn btn--sm" id="table-next"' + (tableState.page >= pages ? " disabled" : "") + ">" + esc(t("next")) + "</button>" +
      "</div></div></section>";

    var backBtn = container.querySelector("#table-back");
    if (backBtn) {
      backBtn.addEventListener("click", function () {
        root.navigate("/system/tables");
      });
    }
    var searchInput = container.querySelector("#table-search");
    var doSearch = function () {
      tableState.keyword = searchInput.value.trim();
      tableState.page = 1;
      reload();
    };
    container.querySelector("#table-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) {
      if (event.key === "Enter") doSearch();
    });
    container.querySelector("#table-reset-btn").addEventListener("click", function () {
      tableState.keyword = "";
      tableState.page = 1;
      reload();
    });
    container.querySelector("#table-prev").addEventListener("click", function () {
      if (tableState.page > 1) {
        tableState.page -= 1;
        reload();
      }
    });
    container.querySelector("#table-next").addEventListener("click", function () {
      if (tableState.page < pages) {
        tableState.page += 1;
        reload();
      }
    });
    container.querySelector("#table-page-size").addEventListener("change", function (event) {
      var size = Number(event.target.value);
      tableState.pageSize = size === 50 || size === 100 ? size : 20;
      tableState.page = 1;
      var prefs = loadPrefs();
      prefs.pageSize = tableState.pageSize;
      savePrefs(prefs);
      reload();
    });
    container.querySelector("#btn-add-record").addEventListener("click", function () {
      openRecordModal(meta, singlePk, null, reload);
    });
    container.querySelector("#btn-columns").addEventListener("click", function () {
      openColumnsModal(meta, tableName, cols, reload);
    });
    container.querySelector("#btn-export-csv").addEventListener("click", function () {
      exportCsv(tableName, meta, cols).catch(function (error) {
        root.toast(t("opFailed", { msg: error.message }), "error");
      });
    });
    Array.prototype.forEach.call(container.querySelectorAll("th[data-sort]"), function (th) {
      th.addEventListener("click", function () {
        var name = th.getAttribute("data-sort");
        if (tableState.sortBy === name) {
          tableState.sortDir = tableState.sortDir === "asc" ? "desc" : "asc";
        } else {
          tableState.sortBy = name;
          tableState.sortDir = "asc";
        }
        tableState.page = 1;
        reload();
      });
    });

    var byId = {};
    items.forEach(function (row) {
      if (singlePk) byId[String(row[singlePk])] = row;
    });
    var toDelete = {};
    var refreshBatchButton = function () {
      var count = Object.keys(toDelete).length;
      var btn = container.querySelector("#btn-batch-delete");
      if (btn) {
        btn.disabled = count === 0;
        btn.textContent = count ? t("batchDelete") + " (" + count + ")" : t("batchDelete");
      }
    };
    var selectAll = container.querySelector("#table-select-all");
    if (selectAll) {
      selectAll.addEventListener("change", function () {
        toDelete = {};
        Array.prototype.forEach.call(container.querySelectorAll(".table-row-check"), function (input) {
          input.checked = selectAll.checked;
          if (input.checked) toDelete[String(input.getAttribute("data-id"))] = true;
        });
        refreshBatchButton();
      });
    }
    Array.prototype.forEach.call(container.querySelectorAll(".table-row-check"), function (input) {
      input.addEventListener("change", function () {
        var id = String(input.getAttribute("data-id"));
        if (input.checked) toDelete[id] = true;
        else delete toDelete[id];
        if (selectAll) selectAll.checked = false;
        refreshBatchButton();
      });
    });
    var batchBtn = container.querySelector("#btn-batch-delete");
    if (batchBtn) {
      batchBtn.addEventListener("click", async function () {
        var ids = Object.keys(toDelete);
        if (!ids.length) return;
        var ok = await root.confirm(t("confirmBatchDelete", { n: ids.length }), t("batchDelete"), true);
        if (!ok) return;
        batchBtn.disabled = true;
        var done = 0;
        var lastErr = "";
        for (var i = 0; i < ids.length; i++) {
          try {
            await api("DELETE", "/api/v1/generic/" + encodeURIComponent(tableName) + "/" + encodeURIComponent(ids[i]));
            done += 1;
          } catch (error) {
            lastErr = error.message;
          }
        }
        root.toast(t("batchDeleted", { n: done }), done ? "success" : "error");
        if (lastErr && done < ids.length) root.toast(t("opFailed", { msg: lastErr }), "error");
        await reload();
      });
    }

    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var row = byId[String(id)];
        if (!row) return;
        if (button.getAttribute("data-act") === "edit") {
          openRecordModal(meta, singlePk, row, reload);
          return;
        }
        var ok = await root.confirm(t("confirmDeleteRecord"), t("delete"), true);
        if (!ok) return;
        try {
          await api("DELETE", "/api/v1/generic/" + encodeURIComponent(tableName) + "/" + encodeURIComponent(String(id)));
          root.toast(t("recordDeleted"), "success");
          await reload();
        } catch (error) {
          root.toast(t("opFailed", { msg: error.message }), "error");
        }
      });
    });
  }

  var lastTableKey = "";

  function resetTableState(key) {
    if (lastTableKey !== key) {
      lastTableKey = key;
      tableState.page = 1;
      tableState.keyword = "";
      tableState.sortBy = "";
      tableState.sortDir = "desc";
    }
  }

  // generic/<table> 菜单页面入口（由 workspace.js 调用）
  root.tablesPage = function (container, route, tableName) {
    resetTableState("generic:" + tableName);
    return renderTable(container, null, tableName);
  };

  // system/tables 与 system/tables/<table>
  root.registerPage("system/tables", function (container, route) {
    if (route && route.subPath) {
      resetTableState("browser:" + route.subPath);
      return renderTable(container, route, null);
    }
    lastTableKey = "";
    return renderTableIndex(container);
  });
})();
