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
  var tableState = { page: 1, pageSize: 20, keyword: "" };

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

  function visibleColumns(meta, rows) {
    var cols = (meta.columns || []).filter(function (c) { return c.name !== "del_flag"; });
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

  async function renderTable(container, route, componentTable) {
    var tableName = route && route.subPath ? route.subPath : componentTable;
    var showBack = !componentTable;
    var metaBody = await api("GET", "/api/v1/meta/tables/" + encodeURIComponent(tableName));
    var meta = metaBody.data || { table: tableName, columns: [], primaryKey: [], label: tableName };
    var singlePk = Array.isArray(meta.primaryKey) && meta.primaryKey.length === 1 ? meta.primaryKey[0] : null;

    var query =
      "?page=" + tableState.page + "&pageSize=" + tableState.pageSize +
      (tableState.keyword ? "&keyword=" + encodeURIComponent(tableState.keyword) : "");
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

    var cols = visibleColumns(meta, items);
    var headCols = cols.map(function (c) {
      return "<th>" + esc(c.label || c.name) + "</th>";
    }).join("");
    var rowsHtml = items
      .map(function (row) {
        var cells = cols
          .map(function (c) {
            return "<td>" + cellHtml(row[c.name]) + "</td>";
          })
          .join("");
        var actions = "";
        if (singlePk) {
          var id = row[singlePk];
          actions =
            '<td class="actions-cell">' +
            '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(id) + '">' + esc(t("editRecord")) + "</button>" +
            '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(id) + '">' + esc(t("deleteRecord")) + "</button>" +
            "</td>";
        }
        return "<tr>" + cells + actions + "</tr>";
      })
      .join("");
    var colCount = cols.length + (singlePk ? 1 : 0);
    if (!rowsHtml) {
      rowsHtml = '<tr><td colspan="' + colCount + '" class="empty">' + esc(t("noData")) + "</td></tr>";
    }

    var actionsHtml = "";
    if (showBack) {
      actionsHtml += '<button type="button" class="btn" id="table-back">' + esc(t("tableBack")) + "</button>";
    }
    actionsHtml += '<button type="button" class="btn btn--primary" id="btn-add-record">' + esc(t("addRecord")) + "</button>";

    var titleHtml =
      esc(meta.label || meta.table) +
      ' <span class="panel-note mono">' + esc(meta.table) + "</span>";

    container.innerHTML =
      pageHead(titleHtml, t("tableRowsNote", { total: total }), actionsHtml) +
      (!singlePk ? '<div class="banner banner--info">' + esc(t("noPrimaryKey")) + "</div>" : "") +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="table-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(tableState.keyword) + '">' +
      '<button type="button" class="btn" id="table-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="table-reset-btn">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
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
    container.querySelector("#btn-add-record").addEventListener("click", function () {
      openRecordModal(meta, singlePk, null, reload);
    });

    var byId = {};
    items.forEach(function (row) {
      if (singlePk) byId[String(row[singlePk])] = row;
    });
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
