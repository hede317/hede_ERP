(function () {
  "use strict";

  // hede_ERP 系统管理页面：用户管理、角色管理（含菜单授权）、菜单管理。
  // 所有接口都在 /api/v1/system/*，后端仅允许 admin 角色访问。
  var root = window.hede_ERP;
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };
  var esc = root.escapeHtml;
  var api = root.api;

  var userState = { page: 1, keyword: "", status: "" };
  var roleState = { page: 1, keyword: "" };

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

  function selectHtml(id, options, selectedValue, disabled) {
    return (
      '<select class="select" id="' + esc(id) + '"' + (disabled ? " disabled" : "") + ">" +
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

  function statusTag(status) {
    var enabled = String(status) === "0";
    return '<span class="tag ' + (enabled ? "tag--ok" : "tag--muted") + '">' + esc(enabled ? t("statusEnabled") : t("statusDisabled")) + "</span>";
  }

  // ==================== 用户管理 ====================
  async function fetchAllRoles() {
    var body = await api("GET", "/api/v1/system/roles?page=1&pageSize=200");
    return (body.data && body.data.items) || [];
  }

  async function renderUsers(container) {
    var query =
      "?page=" + userState.page + "&pageSize=10" +
      "&keyword=" + encodeURIComponent(userState.keyword) +
      "&status=" + encodeURIComponent(userState.status);
    var results = await Promise.all([api("GET", "/api/v1/system/users" + query), fetchAllRoles()]);
    var body = results[0];
    var roles = results[1];
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pageSize = Number(data.page_size) || 10;
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (items.length === 0 && total > 0 && userState.page > 1) {
      userState.page = 1;
      return renderUsers(container);
    }
    var reload = function () { return renderUsers(container); };

    var rows = items
      .map(function (u) {
        var roleTags = (u.roles || [])
          .map(function (r) {
            return '<span class="tag tag--info">' + esc(r.roleName || r.roleKey) + "</span>";
          })
          .join(" ");
        var actions = '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(u.user_id) + '">' + esc(t("edit")) + "</button>";
        if (Number(u.user_id) !== 1) {
          actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(u.user_id) + '">' + esc(t("delete")) + "</button>";
        }
        return (
          "<tr>" +
          '<td class="mono">' + esc(u.user_name) + "</td>" +
          "<td>" + esc(u.nick_name || "—") + "</td>" +
          "<td>" + esc(u.phonenumber || "—") + "</td>" +
          "<td>" + esc(u.email || "—") + "</td>" +
          "<td>" + (roleTags || "—") + "</td>" +
          "<td>" + statusTag(u.status) + "</td>" +
          '<td class="num">' + esc(root.formatDateTime(u.create_time)) + "</td>" +
          '<td class="actions-cell">' + actions + "</td>" +
          "</tr>"
        );
      })
      .join("");

    var statusOptions = [
      { value: "", label: t("allStatus") },
      { value: "0", label: t("statusEnabled") },
      { value: "1", label: t("statusDisabled") },
    ];
    container.innerHTML =
      pageHead(t("usersTitle"), t("usersDesc"), '<button type="button" class="btn btn--primary" id="btn-new-user">' + esc(t("newUser")) + "</button>") +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="user-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(userState.keyword) + '">' +
      selectHtml("user-status", statusOptions, userState.status) +
      '<button type="button" class="btn" id="user-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="user-reset-btn">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colUserName")) + "</th><th>" + esc(t("colNickName")) + "</th><th>" + esc(t("colPhone")) + "</th><th>" + esc(t("colEmail")) + "</th>" +
      "<th>" + esc(t("colRoles")) + "</th><th>" + esc(t("colStatus")) + '</th><th class="num">' + esc(t("colCreatedAt")) + "</th><th>" + esc(t("actions")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      pagerHtml("user", userState.page, pages, total) +
      "</section>";

    var searchInput = container.querySelector("#user-search");
    var doSearch = function () {
      userState.keyword = searchInput.value.trim();
      userState.status = container.querySelector("#user-status").value;
      userState.page = 1;
      reload();
    };
    container.querySelector("#user-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) { if (event.key === "Enter") doSearch(); });
    container.querySelector("#user-reset-btn").addEventListener("click", function () {
      userState.keyword = "";
      userState.status = "";
      userState.page = 1;
      reload();
    });
    container.querySelector("#user-prev").addEventListener("click", function () { if (userState.page > 1) { userState.page -= 1; reload(); } });
    container.querySelector("#user-next").addEventListener("click", function () { if (userState.page < pages) { userState.page += 1; reload(); } });
    container.querySelector("#btn-new-user").addEventListener("click", function () {
      openUserModal(null, roles, reload);
    });

    var byId = {};
    items.forEach(function (u) { byId[String(u.user_id)] = u; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var id = button.getAttribute("data-id");
        var user = byId[id];
        if (!user) return;
        if (button.getAttribute("data-act") === "edit") {
          openUserModal(user, roles, reload);
          return;
        }
        if (!(await root.confirm(t("confirmDeleteUser"), t("delete"), true))) return;
        try {
          await api("DELETE", "/api/v1/system/users/" + user.user_id);
          root.toast(t("userDeleted"), "success");
          await reload();
        } catch (error) {
          root.toast(t("opFailed", { msg: error.message }), "error");
        }
      });
    });
  }

  function openUserModal(user, roles, onDone) {
    var isEdit = !!user;
    var isAdminUser = isEdit && Number(user.user_id) === 1;
    var selectedRoles = isEdit ? (user.role_ids || []).map(String) : [];
    var roleChecks = roles
      .map(function (r) {
        var checked = selectedRoles.indexOf(String(r.role_id)) >= 0;
        var disabled = isAdminUser && Number(r.role_id) === 1 ? " disabled checked" : isAdminUser ? " disabled" : checked ? " checked" : "";
        return (
          '<label class="checkbox-line"><input type="checkbox" class="user-role-cb" value="' + esc(r.role_id) + '"' + disabled + ">" +
          "<span>" + esc(r.role_name) + ' <span class="field-hint mono">' + esc(r.role_key) + "</span></span></label>"
        );
      })
      .join("");
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formUserName"), '<input class="input" id="um-name" value="' + esc(isEdit ? user.user_name : "") + '"' + (isEdit ? " disabled" : "") + ">", { required: !isEdit }) +
      fieldHtml(t("formNickName"), '<input class="input" id="um-nick" value="' + esc(isEdit ? user.nick_name || "" : "") + '">', { required: true }) +
      fieldHtml(t("formPassword"), '<input class="input" type="password" id="um-password" placeholder="' + esc(isEdit ? "••••••" : "") + '" autocomplete="new-password">', { required: !isEdit, hint: t("passwordHint"), full: true }) +
      fieldHtml(t("formPhone"), '<input class="input" id="um-phone" value="' + esc(isEdit ? user.phonenumber || "" : "") + '">') +
      fieldHtml(t("formEmail"), '<input class="input" id="um-email" value="' + esc(isEdit ? user.email || "" : "") + '">') +
      fieldHtml(t("colStatus"), selectHtml("um-status", [{ value: "0", label: t("statusEnabled") }, { value: "1", label: t("statusDisabled") }], isEdit ? String(user.status) : "0", isAdminUser)) +
      '<div class="field-row field-row--full"><span class="field-label">' + esc(t("colRoles")) + '</span><div class="toolbar-group">' + (roleChecks || "—") + "</div></div>" +
      "</div>" +
      '<p class="modal-error" id="um-error"></p>';

    root.openModal({
      title: isEdit ? t("editUser") : t("newUser"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "user-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#um-error");
            errEl.textContent = "";
            var userName = h.body.querySelector("#um-name").value.trim();
            var nickName = h.body.querySelector("#um-nick").value.trim();
            var password = h.body.querySelector("#um-password").value;
            if (!isEdit && !userName) { errEl.textContent = t("requiredField", { field: t("formUserName") }); return; }
            if (!nickName) { errEl.textContent = t("requiredField", { field: t("formNickName") }); return; }
            if (!isEdit && password.length < 6) { errEl.textContent = t("requiredField", { field: t("formPassword") }); return; }
            if (isEdit && password && password.length < 6) { errEl.textContent = t("requiredField", { field: t("formPassword") }); return; }
            var roleIds = [];
            Array.prototype.forEach.call(h.body.querySelectorAll(".user-role-cb"), function (cb) {
              if (cb.checked) roleIds.push(Number(cb.value));
            });
            var payload = {
              nickName: nickName,
              phonenumber: h.body.querySelector("#um-phone").value.trim(),
              email: h.body.querySelector("#um-email").value.trim(),
              status: h.body.querySelector("#um-status").value,
              roleIds: roleIds,
            };
            if (!isEdit) {
              payload.userName = userName;
              payload.password = password;
            } else if (password) {
              payload.password = password;
            }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/system/users/" + user.user_id, payload);
              else await api("POST", "/api/v1/system/users", payload);
              root.toast(t("userSaved"), "success");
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

  // ==================== 角色管理 ====================
  function sortMenus(menus) {
    return menus.slice().sort(function (a, b) {
      if (Number(a.parent_id) !== Number(b.parent_id)) return Number(a.parent_id) - Number(b.parent_id);
      if (Number(a.order_num) !== Number(b.order_num)) return Number(a.order_num) - Number(b.order_num);
      return Number(a.menu_id) - Number(b.menu_id);
    });
  }

  async function renderRoles(container) {
    var query = "?page=" + roleState.page + "&pageSize=10&keyword=" + encodeURIComponent(roleState.keyword);
    var results = await Promise.all([api("GET", "/api/v1/system/roles" + query), api("GET", "/api/v1/system/menus")]);
    var body = results[0];
    var menus = Array.isArray(results[1].data) ? results[1].data : [];
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pageSize = Number(data.page_size) || 10;
    var pages = Math.max(1, Math.ceil(total / pageSize));
    var reload = function () { return renderRoles(container); };

    var rows = items
      .map(function (r) {
        var actions = '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(r.role_id) + '">' + esc(t("edit")) + "</button>";
        if (Number(r.role_id) !== 1) {
          actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(r.role_id) + '">' + esc(t("delete")) + "</button>";
        }
        return (
          "<tr>" +
          "<td>" + esc(r.role_name) + "</td>" +
          '<td class="mono">' + esc(r.role_key) + "</td>" +
          '<td class="num">' + esc(r.role_sort) + "</td>" +
          '<td class="num">' + esc(r.user_count === null || r.user_count === undefined ? 0 : r.user_count) + "</td>" +
          '<td class="num">' + esc((r.menu_ids || []).length) + "</td>" +
          "<td>" + statusTag(r.status) + "</td>" +
          "<td>" + esc(r.remark || "—") + "</td>" +
          '<td class="actions-cell">' + actions + "</td>" +
          "</tr>"
        );
      })
      .join("");

    container.innerHTML =
      pageHead(t("rolesTitle"), t("rolesDesc"), '<button type="button" class="btn btn--primary" id="btn-new-role">' + esc(t("newRole")) + "</button>") +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="role-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(roleState.keyword) + '">' +
      '<button type="button" class="btn" id="role-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="role-reset-btn">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colRoleName")) + "</th><th>" + esc(t("colRoleKey")) + '</th><th class="num">' + esc(t("colSort")) + '</th><th class="num">' + esc(t("colUserCount")) + "</th>" +
      '<th class="num">' + esc(t("formMenuIds")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("colRemark")) + "</th><th>" + esc(t("actions")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="8" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      pagerHtml("role", roleState.page, pages, total) +
      "</section>";

    var searchInput = container.querySelector("#role-search");
    var doSearch = function () {
      roleState.keyword = searchInput.value.trim();
      roleState.page = 1;
      reload();
    };
    container.querySelector("#role-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) { if (event.key === "Enter") doSearch(); });
    container.querySelector("#role-reset-btn").addEventListener("click", function () {
      roleState.keyword = "";
      roleState.page = 1;
      reload();
    });
    container.querySelector("#role-prev").addEventListener("click", function () { if (roleState.page > 1) { roleState.page -= 1; reload(); } });
    container.querySelector("#role-next").addEventListener("click", function () { if (roleState.page < pages) { roleState.page += 1; reload(); } });
    container.querySelector("#btn-new-role").addEventListener("click", function () {
      openRoleModal(null, menus, reload);
    });

    var byId = {};
    items.forEach(function (r) { byId[String(r.role_id)] = r; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var role = byId[button.getAttribute("data-id")];
        if (!role) return;
        if (button.getAttribute("data-act") === "edit") {
          openRoleModal(role, menus, reload);
          return;
        }
        if (!(await root.confirm(t("confirmDeleteRole"), t("delete"), true))) return;
        try {
          await api("DELETE", "/api/v1/system/roles/" + role.role_id);
          root.toast(t("roleDeleted"), "success");
          await reload();
        } catch (error) {
          root.toast(t("opFailed", { msg: error.message }), "error");
        }
      });
    });
  }

  function openRoleModal(role, menus, onDone) {
    var isEdit = !!role;
    var isAdminRole = isEdit && role.role_key === "admin";
    var selected = (isEdit ? role.menu_ids || [] : []).map(String);
    var ordered = sortMenus(menus);
    var roots = ordered.filter(function (m) { return Number(m.parent_id) === 0; });
    var checks = roots
      .map(function (rootMenu) {
        var row =
          '<div class="checkbox-line"><input type="checkbox" class="role-menu-cb role-menu-root" value="' + esc(rootMenu.menu_id) + '"' +
          (isAdminRole || selected.indexOf(String(rootMenu.menu_id)) >= 0 ? " checked" : "") + (isAdminRole ? " disabled" : "") + ">" +
          "<span><strong>" + esc(rootMenu.title || rootMenu.menu_name) + '</strong> <span class="field-hint mono">' + esc(rootMenu.path || rootMenu.perms || "") + "</span></span></div>";
        var children = ordered.filter(function (m) { return Number(m.parent_id) === Number(rootMenu.menu_id); });
        row += children
          .map(function (child) {
            return (
              '<div class="checkbox-line" style="margin-inline-start:22px"><input type="checkbox" class="role-menu-cb" value="' + esc(child.menu_id) + '"' +
              (isAdminRole || selected.indexOf(String(child.menu_id)) >= 0 ? " checked" : "") + (isAdminRole ? " disabled" : "") + ">" +
              "<span>" + esc(child.title || child.menu_name) + ' <span class="field-hint mono">' + esc(child.perms || "") + "</span></span></div>"
            );
          })
          .join("");
        return row;
      })
      .join("");

    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formRoleName"), '<input class="input" id="role-name" value="' + esc(isEdit ? role.role_name : "") + '">', { required: true }) +
      fieldHtml(t("formRoleKey"), '<input class="input" id="role-key" value="' + esc(isEdit ? role.role_key : "") + '"' + (isAdminRole ? " disabled" : "") + '>', { required: !isAdminRole }) +
      fieldHtml(t("formRoleSort"), '<input class="input input--num" id="role-sort" inputmode="numeric" value="' + esc(isEdit ? role.role_sort : "10") + '">') +
      fieldHtml(t("colStatus"), selectHtml("role-status", [{ value: "0", label: t("statusEnabled") }, { value: "1", label: t("statusDisabled") }], isEdit ? String(role.status) : "0", isAdminRole)) +
      fieldHtml(t("colRemark"), '<input class="input" id="role-remark" value="' + esc(isEdit ? role.remark || "" : "") + '">', { full: true }) +
      '<div class="field-row field-row--full"><span class="field-label">' + esc(t("formMenuIds")) + "</span>" +
      '<div class="role-menu-tree">' + (checks || "—") + "</div></div>" +
      "</div>" +
      '<p class="modal-error" id="role-error"></p>';

    root.openModal({
      title: isEdit ? t("editRole") : t("newRole"),
      size: "lg",
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "role-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#role-error");
            errEl.textContent = "";
            var roleName = h.body.querySelector("#role-name").value.trim();
            var roleKey = h.body.querySelector("#role-key").value.trim();
            if (!roleName) { errEl.textContent = t("requiredField", { field: t("formRoleName") }); return; }
            if (!isAdminRole && !roleKey) { errEl.textContent = t("requiredField", { field: t("formRoleKey") }); return; }
            var menuIds = [];
            Array.prototype.forEach.call(h.body.querySelectorAll(".role-menu-cb"), function (cb) {
              if (cb.checked) menuIds.push(Number(cb.value));
            });
            var payload = {
              roleName: roleName,
              roleKey: isAdminRole ? "admin" : roleKey,
              roleSort: Number(h.body.querySelector("#role-sort").value) || 0,
              status: h.body.querySelector("#role-status").value,
              remark: h.body.querySelector("#role-remark").value.trim(),
            };
            if (!isAdminRole) payload.menuIds = menuIds;
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/system/roles/" + role.role_id, payload);
              else await api("POST", "/api/v1/system/roles", payload);
              root.toast(t("roleSaved"), "success");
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

  // ==================== 菜单管理 ====================
  var MENU_TYPE_KEY = { M: "typeDir", C: "typeMenu", F: "typeButton" };

  async function renderMenus(container) {
    var body = await api("GET", "/api/v1/system/menus");
    var menus = Array.isArray(body.data) ? body.data : [];
    var reload = function () { return renderMenus(container); };
    var ordered = sortMenus(menus);
    var roots = ordered.filter(function (m) { return Number(m.parent_id) === 0; });
    var flat = [];
    roots.forEach(function (rootMenu) {
      flat.push({ menu: rootMenu, depth: 0 });
      ordered
        .filter(function (m) { return Number(m.parent_id) === Number(rootMenu.menu_id); })
        .forEach(function (child) { flat.push({ menu: child, depth: 1 }); });
    });
    var titleById = {};
    menus.forEach(function (m) { titleById[String(m.menu_id)] = m.title || m.menu_name; });

    var rows = flat
      .map(function (entry) {
        var m = entry.menu;
        var indent = entry.depth ? '<span class="cell-null">└ </span>' : "";
        var nameHtml = indent + esc(m.title || m.menu_name) + (m.menu_name && m.menu_name !== (m.title || m.menu_name) ? ' <span class="cell-null">(' + esc(m.menu_name) + ")</span>" : "");
        var actions = '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(m.menu_id) + '">' + esc(t("edit")) + "</button>";
        if (Number(m.menu_id) >= 100) {
          actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(m.menu_id) + '">' + esc(t("delete")) + "</button>";
        }
        return (
          "<tr>" +
          "<td>" + nameHtml + "</td>" +
          '<td><span class="tag ' + (m.menu_type === "M" ? "tag--info" : m.menu_type === "F" ? "tag--muted" : "tag--ok") + '">' + esc(t(MENU_TYPE_KEY[m.menu_type] || "typeMenu")) + "</span></td>" +
          '<td class="mono">' + esc(m.path || "—") + "</td>" +
          '<td class="mono">' + esc(m.component || "—") + "</td>" +
          '<td class="mono">' + esc(m.perms || "—") + "</td>" +
          '<td class="num">' + esc(m.order_num) + "</td>" +
          "<td>" + esc(String(m.visible) === "0" ? t("visibleYes") : t("visibleNo")) + "</td>" +
          "<td>" + statusTag(m.status) + "</td>" +
          '<td class="actions-cell">' + actions + "</td>" +
          "</tr>"
        );
      })
      .join("");

    container.innerHTML =
      pageHead(t("menusTitle"), t("menusDesc"), '<button type="button" class="btn btn--primary" id="btn-new-menu">' + esc(t("newMenu")) + "</button>") +
      '<section class="panel">' +
      '<div class="panel-head"><h2 class="panel-title">' + esc(t("menusTitle")) + '</h2><span class="panel-note">' + esc(t("totalRecords", { n: menus.length })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + esc(t("colMenuName")) + "</th><th>" + esc(t("colType")) + "</th><th>" + esc(t("colPath")) + "</th><th>" + esc(t("colComponent")) + "</th>" +
      "<th>" + esc(t("colPerms")) + '</th><th class="num">' + esc(t("colSort")) + "</th><th>" + esc(t("colVisible")) + "</th><th>" + esc(t("colStatus")) + "</th><th>" + esc(t("actions")) + "</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="9" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div></section>";

    container.querySelector("#btn-new-menu").addEventListener("click", function () {
      openMenuModal(null, menus, titleById, reload);
    });
    var byId = {};
    menus.forEach(function (m) { byId[String(m.menu_id)] = m; });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var menu = byId[button.getAttribute("data-id")];
        if (!menu) return;
        if (button.getAttribute("data-act") === "edit") {
          openMenuModal(menu, menus, titleById, reload);
          return;
        }
        if (!(await root.confirm(t("confirmDeleteMenu"), t("delete"), true))) return;
        try {
          await api("DELETE", "/api/v1/system/menus/" + menu.menu_id);
          root.toast(t("menuDeleted"), "success");
          await reload();
        } catch (error) {
          root.toast(t("opFailed", { msg: error.message }), "error");
        }
      });
    });
  }

  function openMenuModal(menu, menus, titleById, onDone) {
    var isEdit = !!menu;
    var parentOptions = [{ value: "0", label: t("topMenu") }].concat(
      sortMenus(menus)
        .filter(function (m) {
          if (isEdit && Number(m.menu_id) === Number(menu.menu_id)) return false;
          return m.menu_type === "M" || m.menu_type === "C";
        })
        .map(function (m) {
          var prefix = Number(m.parent_id) === 0 ? "" : "　└ ";
          return { value: m.menu_id, label: prefix + (m.title || m.menu_name) + " (" + m.menu_id + ")" };
        })
    );
    var typeOptions = [
      { value: "M", label: t("typeDir") },
      { value: "C", label: t("typeMenu") },
      { value: "F", label: t("typeButton") },
    ];
    var visibleOptions = [
      { value: "0", label: t("visibleYes") },
      { value: "1", label: t("visibleNo") },
    ];
    var statusOptions = [
      { value: "0", label: t("statusEnabled") },
      { value: "1", label: t("statusDisabled") },
    ];
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formParentMenu"), selectHtml("menu-parent", parentOptions, isEdit ? menu.parent_id : "0")) +
      fieldHtml(t("formMenuType"), selectHtml("menu-type", typeOptions, isEdit ? menu.menu_type : "C")) +
      fieldHtml(t("colMenuName"), '<input class="input" id="menu-name" value="' + esc(isEdit ? menu.menu_name : "") + '">', { required: true }) +
      fieldHtml(t("colSort"), '<input class="input input--num" id="menu-order" inputmode="numeric" value="' + esc(isEdit ? menu.order_num : "10") + '">') +
      fieldHtml(t("colPath"), '<input class="input" id="menu-path" value="' + esc(isEdit ? menu.path || "" : "") + '" placeholder="/system/xxx">') +
      fieldHtml(t("colComponent"), '<input class="input" id="menu-component" value="' + esc(isEdit ? menu.component || "" : "") + '" placeholder="system/xxx">') +
      fieldHtml(t("colIcon"), '<input class="input" id="menu-icon" value="' + esc(isEdit ? menu.icon || "" : "") + '">') +
      fieldHtml(t("colPerms"), '<input class="input" id="menu-perms" value="' + esc(isEdit ? menu.perms || "" : "") + '">') +
      fieldHtml(t("colVisible"), selectHtml("menu-visible", visibleOptions, isEdit ? String(menu.visible) : "0")) +
      fieldHtml(t("colStatus"), selectHtml("menu-status", statusOptions, isEdit ? String(menu.status) : "0")) +
      "</div>" +
      '<p class="modal-error" id="menu-error"></p>';

    root.openModal({
      title: isEdit ? t("editMenu") : t("newMenu"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "menu-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#menu-error");
            errEl.textContent = "";
            var menuName = h.body.querySelector("#menu-name").value.trim();
            if (!menuName) { errEl.textContent = t("requiredField", { field: t("colMenuName") }); return; }
            var payload = {
              parentId: Number(h.body.querySelector("#menu-parent").value) || 0,
              menuName: menuName,
              menuType: h.body.querySelector("#menu-type").value,
              orderNum: Number(h.body.querySelector("#menu-order").value) || 0,
              path: h.body.querySelector("#menu-path").value.trim(),
              component: h.body.querySelector("#menu-component").value.trim(),
              icon: h.body.querySelector("#menu-icon").value.trim(),
              perms: h.body.querySelector("#menu-perms").value.trim(),
              visible: h.body.querySelector("#menu-visible").value,
              status: h.body.querySelector("#menu-status").value,
            };
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/system/menus/" + menu.menu_id, payload);
              else await api("POST", "/api/v1/system/menus", payload);
              root.toast(t("menuSaved"), "success");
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

  // ==================== 翻译工作台（多语言特色） ====================
  var transState = { namespace: "menu", keyword: "", page: 1 };
  var logState = { tab: "oper", page: 1, keyword: "" };

  async function renderTranslations(container) {
    var query =
      "?namespace=" + encodeURIComponent(transState.namespace) +
      "&keyword=" + encodeURIComponent(transState.keyword) +
      "&page=" + transState.page + "&pageSize=10";
    var results = await Promise.all([
      api("GET", "/api/v1/system/i18n/coverage"),
      api("GET", "/api/v1/system/i18n/entries" + query),
    ]);
    var cov = results[0].data || {};
    var data = results[1].data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 10)));
    if (items.length === 0 && total > 0 && transState.page > 1) {
      transState.page = 1;
      return renderTranslations(container);
    }
    var reload = function () { return renderTranslations(container); };
    var locales = cov.locales || [];
    var namespaces = cov.namespaces || [];

    var cards = locales
      .map(function (loc) {
        var miss = Number((cov.missing || {})[loc.code] || 0);
        return (
          '<div class="stat"><div class="stat-label">' + esc(loc.native) + ' <span class="mono">' + esc(loc.code) + (loc.rtl ? " · RTL" : "") + "</span></div>" +
          '<div class="stat-value" style="font-size:22px">' + esc((cov.totals || {})[loc.code] || 0) + "</div>" +
          "<div class=\"stat-foot\">" +
          (miss
            ? '<span class="tag tag--warn">' + esc(t("translationMissing")) + " " + miss + "</span>"
            : '<span class="tag tag--ok">100%</span>') +
          "</div></div>"
        );
      })
      .join("");

    var nsOptions = namespaces.map(function (n) {
      return { value: n.namespace, label: n.namespace + " (" + n.keys + ")" };
    });
    var headCols = locales
      .map(function (loc) {
        return "<th>" + esc(loc.native) + ' <span class="field-hint mono">' + esc(loc.code) + "</span></th>";
      })
      .join("");
    var rows = items
      .map(function (item) {
        var cells = locales
          .map(function (loc) {
            var text = item.texts ? item.texts[loc.code] : null;
            if (text === null || text === undefined || text === "") {
              return (
                '<td><button type="button" class="btn-link btn-link--warn trans-cell" data-key="' + esc(item.entityKey) +
                '" data-locale="' + esc(loc.code) + '" data-text="">' + esc(t("translationEmpty")) + "</button></td>"
              );
            }
            return (
              '<td><button type="button" class="btn-link trans-cell" data-key="' + esc(item.entityKey) +
              '" data-locale="' + esc(loc.code) + '" data-text="' + esc(text) + '"><span class="cell-clip" title="' + esc(text) + '">' +
              esc(text) + "</span></button></td>"
            );
          })
          .join("");
        return '<tr><td class="mono">' + esc(item.entityKey) + "</td>" + cells + "</tr>";
      })
      .join("");

    container.innerHTML =
      pageHead(
        t("translationTitle"),
        t("translationDesc"),
        '<button type="button" class="btn btn--primary" id="btn-new-trans">' + esc(t("translationAdd")) + "</button>"
      ) +
      '<section class="stats">' + cards + "</section>" +
      '<section class="panel">' +
      '<div class="toolbar">' +
      '<div class="toolbar-group">' +
      selectHtml("trans-namespace", nsOptions, transState.namespace) +
      '<input class="input input--search" id="trans-search" placeholder="' + esc(t("translationSearchPlaceholder")) + '" value="' + esc(transState.keyword) + '">' +
      '<button type="button" class="btn" id="trans-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="trans-reset-btn">' + esc(t("reset")) + "</button>" +
      "</div>" +
      '<span class="panel-note">' + esc(t("translationKeys") + ": " + (cov.keyCount || 0) + " · " + t("translationEntries") + ": " + (cov.entriesTotal || 0)) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("translationKey")) + "</th>" + headCols + "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      pagerHtml("trans", transState.page, pages, total) +
      "</section>";

    container.querySelector("#trans-namespace").addEventListener("change", function (event) {
      transState.namespace = event.target.value;
      transState.page = 1;
      reload();
    });
    var searchInput = container.querySelector("#trans-search");
    var doSearch = function () {
      transState.keyword = searchInput.value.trim();
      transState.page = 1;
      reload();
    };
    container.querySelector("#trans-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) {
      if (event.key === "Enter") doSearch();
    });
    container.querySelector("#trans-reset-btn").addEventListener("click", function () {
      transState.keyword = "";
      transState.page = 1;
      reload();
    });
    container.querySelector("#trans-prev").addEventListener("click", function () {
      if (transState.page > 1) {
        transState.page -= 1;
        reload();
      }
    });
    container.querySelector("#trans-next").addEventListener("click", function () {
      if (transState.page < pages) {
        transState.page += 1;
        reload();
      }
    });
    container.querySelector("#btn-new-trans").addEventListener("click", function () {
      openTransModal({ isNew: true, namespace: transState.namespace, entityKey: "", locale: "zh-CN", text: "" }, reload);
    });
    Array.prototype.forEach.call(container.querySelectorAll(".trans-cell"), function (button) {
      button.addEventListener("click", function () {
        openTransModal(
          {
            isNew: false,
            namespace: transState.namespace,
            entityKey: button.getAttribute("data-key"),
            locale: button.getAttribute("data-locale"),
            text: button.getAttribute("data-text"),
          },
          reload
        );
      });
    });
  }

  function openTransModal(opts, onDone) {
    var locales = i18n.localeList().map(function (item) {
      return { value: item.tag, label: item.native + " (" + item.tag + ")" };
    });
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(
        t("translationNamespace"),
        '<input class="input" id="tr-namespace" value="' + esc(opts.namespace || "") + '" placeholder="' + esc(t("translationNsPlaceholder")) + '"' + (opts.isNew ? "" : " readonly") + ">",
        { required: true }
      ) +
      fieldHtml(t("translationLocale"), selectHtml("tr-locale", locales, opts.locale || "zh-CN", !opts.isNew), { required: true }) +
      fieldHtml(
        t("translationKey"),
        '<input class="input" id="tr-key" value="' + esc(opts.entityKey || "") + '" placeholder="' + esc(t("translationKeyPlaceholder")) + '"' + (opts.isNew ? "" : " readonly") + ">",
        { required: true, full: true }
      ) +
      '<label class="field-row field-row--full"><span class="field-label">' + esc(t("translationText")) + '<span class="req">*</span></span>' +
      '<textarea class="textarea" id="tr-text" rows="3">' + esc(opts.text || "") + "</textarea></label>" +
      "</div>" +
      '<p class="field-hint">' + esc(t("translationEffective")) + "</p>" +
      '<p class="modal-error" id="tr-error"></p>';

    root.openModal({
      title: t("translationEdit"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "tr-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#tr-error");
            errEl.textContent = "";
            var payload = {
              namespace: h.body.querySelector("#tr-namespace").value.trim(),
              entityKey: h.body.querySelector("#tr-key").value.trim(),
              locale: h.body.querySelector("#tr-locale").value,
              text: h.body.querySelector("#tr-text").value.trim(),
            };
            if (!payload.namespace || !payload.entityKey) {
              errEl.textContent = t("requiredField", { field: t("translationKey") });
              return;
            }
            if (!payload.text) {
              errEl.textContent = t("requiredField", { field: t("translationText") });
              return;
            }
            btn.disabled = true;
            try {
              await api("PUT", "/api/v1/system/i18n/entries", payload);
              root.toast(t("translationSaved"), "success");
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

  // ==================== 日志审计（操作日志 / 登录日志） ====================
  async function renderLogs(container) {
    var isOper = logState.tab === "oper";
    var endpoint = isOper ? "/api/v1/system/oper-logs" : "/api/v1/system/login-logs";
    var body = await api("GET", endpoint + "?page=" + logState.page + "&pageSize=15&keyword=" + encodeURIComponent(logState.keyword));
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 15)));
    if (items.length === 0 && total > 0 && logState.page > 1) {
      logState.page = 1;
      return renderLogs(container);
    }
    var reload = function () { return renderLogs(container); };
    var tabs =
      '<div class="toolbar-group">' +
      '<button type="button" class="btn' + (isOper ? " btn--primary" : "") + '" id="log-tab-oper">' + esc(t("logOper")) + "</button>" +
      '<button type="button" class="btn' + (!isOper ? " btn--primary" : "") + '" id="log-tab-login">' + esc(t("logLogin")) + "</button>" +
      "</div>";
    var head;
    var rows;
    if (isOper) {
      head =
        "<th>" + esc(t("colLogTime")) + "</th><th>" + esc(t("colLogUser")) + "</th><th>" + esc(t("colLogMethod")) + "</th>" +
        "<th>" + esc(t("colLogAction")) + "</th><th>" + esc(t("colLogPath")) + "</th><th>" + esc(t("colLogResult")) + "</th>" +
        '<th class="num">' + esc(t("colLogCost")) + "</th><th>" + esc(t("actions")) + "</th>";
      rows = items
        .map(function (x) {
          var ok = Number(x.status) === 0;
          return (
            "<tr>" +
            '<td class="num">' + esc(root.formatDateTime(x.oper_time)) + "</td>" +
            "<td>" + esc(x.oper_name || "—") + "</td>" +
            '<td class="mono">' + esc(x.request_method || "—") + "</td>" +
            '<td><span class="cell-clip" title="' + esc(x.title || "") + '">' + esc(x.title || "—") + "</span></td>" +
            '<td class="mono"><span class="cell-clip" title="' + esc(x.oper_url || "") + '">' + esc(x.oper_url || "—") + "</span></td>" +
            '<td><span class="tag ' + (ok ? "tag--ok" : "tag--danger") + '">' + esc(ok ? t("logSuccess") : t("logFail")) + "</span>" +
            (ok ? "" : ' <span class="field-hint">' + esc(x.error_msg || "") + "</span>") + "</td>" +
            '<td class="num">' + esc(x.cost_time === null || x.cost_time === undefined ? "—" : x.cost_time) + "</td>" +
            '<td class="actions-cell"><button type="button" class="btn-link" data-log-detail="' + esc(x.oper_id) + '">' + esc(t("logDetail")) + "</button></td>" +
            "</tr>"
          );
        })
        .join("");
    } else {
      head =
        "<th>" + esc(t("colLogTime")) + "</th><th>" + esc(t("colLogUser")) + "</th><th>" + esc(t("colLogIp")) + "</th>" +
        "<th>" + esc(t("colLogResult")) + "</th><th>" + esc(t("colLogMsg")) + "</th>";
      rows = items
        .map(function (x) {
          var ok = String(x.status) === "0";
          return (
            "<tr>" +
            '<td class="num">' + esc(root.formatDateTime(x.login_time)) + "</td>" +
            "<td>" + esc(x.user_name || "—") + "</td>" +
            '<td class="mono">' + esc(x.ipaddr || "—") + "</td>" +
            '<td><span class="tag ' + (ok ? "tag--ok" : "tag--danger") + '">' + esc(ok ? t("logSuccess") : t("logFail")) + "</span></td>" +
            "<td>" + esc(x.msg || "—") + "</td>" +
            "</tr>"
          );
        })
        .join("");
    }
    container.innerHTML =
      pageHead(t("logsTitle"), t("logsDesc")) +
      '<section class="panel">' +
      '<div class="toolbar">' +
      tabs +
      '<div class="toolbar-group">' +
      '<input class="input input--search" id="log-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(logState.keyword) + '">' +
      '<button type="button" class="btn" id="log-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="log-reset-btn">' + esc(t("reset")) + "</button>" +
      (isOper ? '<button type="button" class="btn" id="log-export-btn">' + esc(t("logExportXlsx")) + "</button>" : "") +
      (isOper ? '<button type="button" class="btn" id="log-export-csv-btn">' + esc(t("logExportCsv")) + "</button>" : "") +
      "</div>" +
      '<span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span>" +
      "</div>" +
      '<div class="table-wrap"><table><thead><tr>' + head + "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="' + (isOper ? 8 : 5) + '" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" +
      pagerHtml("log", logState.page, pages, total) +
      "</section>";

    container.querySelector("#log-tab-oper").addEventListener("click", function () {
      logState.tab = "oper";
      logState.page = 1;
      logState.keyword = "";
      reload();
    });
    container.querySelector("#log-tab-login").addEventListener("click", function () {
      logState.tab = "login";
      logState.page = 1;
      logState.keyword = "";
      reload();
    });
    var searchInput = container.querySelector("#log-search");
    var doSearch = function () {
      logState.keyword = searchInput.value.trim();
      logState.page = 1;
      reload();
    };
    container.querySelector("#log-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) {
      if (event.key === "Enter") doSearch();
    });
    container.querySelector("#log-reset-btn").addEventListener("click", function () {
      logState.keyword = "";
      logState.page = 1;
      reload();
    });
    var logExportBtn = container.querySelector("#log-export-btn");
    if (logExportBtn) logExportBtn.addEventListener("click", async function () {
      logExportBtn.disabled = true;
      try {
        var exportUrl = root.apiBase + "/api/v1/system/oper-logs/export?format=xlsx&keyword=" + encodeURIComponent(logState.keyword) + "&lang=" + encodeURIComponent(i18n.current());
        var exportResp = await fetch(exportUrl, {
          headers: { Authorization: "Bearer " + (root.getToken ? root.getToken() : ""), "X-Locale": i18n.tag() },
        });
        if (!exportResp.ok) {
          var exportMsg = "HTTP " + exportResp.status;
          try { var exportErr = await exportResp.json(); exportMsg = (exportErr && (exportErr.msg || exportErr.error)) || exportMsg; } catch (e) {}
          throw new Error(exportMsg);
        }
        var exportBlob = await exportResp.blob();
        var exportLink = URL.createObjectURL(exportBlob);
        var exportAnchor = document.createElement("a"); exportAnchor.href = exportLink; exportAnchor.download = "oper-logs.xlsx";
        document.body.appendChild(exportAnchor); exportAnchor.click(); document.body.removeChild(exportAnchor);
        URL.revokeObjectURL(exportLink);
        root.toast(t("logExportedXlsx"), "success");
      } catch (error) { root.toast(error.message, "error"); } finally { logExportBtn.disabled = false; }
    });
    // Day 15：操作日志 CSV 导出（后端统一防公式注入转义）
    var logExportCsvBtn = container.querySelector("#log-export-csv-btn");
    if (logExportCsvBtn) logExportCsvBtn.addEventListener("click", async function () {
      logExportCsvBtn.disabled = true;
      try {
        var csvRes = await api("GET", "/api/v1/system/oper-logs/export?format=csv&keyword=" + encodeURIComponent(logState.keyword));
        var csvText = (csvRes && csvRes.data && csvRes.data.csv) || "";
        var csvBlob = new Blob([csvText], { type: "text/csv;charset=utf-8" });
        var csvLink = URL.createObjectURL(csvBlob);
        var csvAnchor = document.createElement("a"); csvAnchor.href = csvLink; csvAnchor.download = "oper-logs.csv";
        document.body.appendChild(csvAnchor); csvAnchor.click(); document.body.removeChild(csvAnchor);
        URL.revokeObjectURL(csvLink);
        root.toast(t("logExportedCsv"), "success");
      } catch (error) { root.toast(error.message, "error"); } finally { logExportCsvBtn.disabled = false; }
    });
    // Day 15：操作日志详情弹窗
    Array.prototype.forEach.call(container.querySelectorAll("[data-log-detail]"), function (button) {
      button.addEventListener("click", async function () {
        var logId = button.getAttribute("data-log-detail");
        try {
          var detailRes = await api("GET", "/api/v1/system/oper-logs/" + logId);
          var row = (detailRes && detailRes.data) || {};
          var kv = function (label, value) {
            return '<div class="detail-item"><span class="detail-label">' + esc(label) + '</span><span class="detail-value">' + esc(value === null || value === undefined || value === "" ? "—" : value) + "</span></div>";
          };
          var okStatus = Number(row.status) === 0;
          var body =
            '<div class="detail-grid">' +
            kv(t("colLogTime"), root.formatDateTime(row.oper_time)) +
            kv(t("colLogUser"), row.oper_name) +
            kv(t("colLogMethod"), row.request_method) +
            kv(t("colLogAction"), row.title) +
            kv(t("colLogPath"), row.oper_url) +
            kv(t("colLogIp"), row.oper_ip) +
            kv(t("colLogResult"), okStatus ? t("logSuccess") : t("logFail")) +
            kv(t("colLogCost"), row.cost_time) +
            "</div>" +
            '<div class="detail-grid">' +
            '<div class="detail-item" style="grid-column:1/-1"><span class="detail-label">' + esc(t("logParam")) + '</span><pre class="log-detail-json">' + esc(row.oper_param || "—") + "</pre></div>" +
            '<div class="detail-item" style="grid-column:1/-1"><span class="detail-label">' + esc(t("logResult")) + '</span><pre class="log-detail-json">' + esc(row.json_result || "—") + "</pre></div>" +
            (row.error_msg ? '<div class="detail-item" style="grid-column:1/-1"><span class="detail-label">' + esc(t("logError")) + '</span><pre class="log-detail-json">' + esc(row.error_msg) + "</pre></div>" : "") +
            "</div>";
          root.openModal({ title: t("logDetailTitle") + " · " + (row.oper_id || logId), size: "lg", body: body, footer: [{ label: t("close"), onClick: function (h) { h.close(); } }] });
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
    container.querySelector("#log-prev").addEventListener("click", function () {
      if (logState.page > 1) {
        logState.page -= 1;
        reload();
      }
    });
    container.querySelector("#log-next").addEventListener("click", function () {
      if (logState.page < pages) {
        logState.page += 1;
        reload();
      }
    });
  }

  // ==================== 字典管理 ====================
  var dictState = { selectedType: "", keyword: "", page: 1 };

  async function renderDicts(container) {
    var typesRes = await api("GET", "/api/v1/system/dicts/types?page=1&pageSize=100");
    var types = (typesRes.data && typesRes.data.items) || [];
    if (!dictState.selectedType && types.length) dictState.selectedType = types[0].dict_type;
    var dataRes = await api(
      "GET",
      "/api/v1/system/dicts/data?dictType=" + encodeURIComponent(dictState.selectedType) +
        "&keyword=" + encodeURIComponent(dictState.keyword) +
        "&page=" + dictState.page + "&pageSize=50"
    );
    var ddata = dataRes.data || {};
    var items = Array.isArray(ddata.items) ? ddata.items : [];
    var total = Number(ddata.total) || 0;
    var reload = function () { return renderDicts(container); };

    var typeRows = types
      .map(function (tItem) {
        var active = tItem.dict_type === dictState.selectedType;
        var actions =
          '<button type="button" class="btn-link' + (active ? " btn-link--ok" : "") + '" data-act="select" data-type="' + esc(tItem.dict_type) + '">' + esc(t("dictData")) + "</button>";
        if (root.can("system:dict:edit")) {
          actions += '<button type="button" class="btn-link" data-act="edit-type" data-id="' + esc(tItem.dict_id) + '">' + esc(t("edit")) + "</button>";
        }
        if (root.can("system:dict:delete")) {
          actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete-type" data-id="' + esc(tItem.dict_id) + '">' + esc(t("delete")) + "</button>";
        }
        return (
          "<tr" + (active ? ' style="background:rgba(64,158,255,0.08)"' : "") + ">" +
          "<td>" + esc(tItem.dict_name) + "</td>" +
          '<td class="mono">' + esc(tItem.dict_type) + "</td>" +
          '<td class="num">' + esc(tItem.data_count === null || tItem.data_count === undefined ? 0 : tItem.data_count) + "</td>" +
          '<td class="actions-cell">' + actions + "</td></tr>"
        );
      })
      .join("");

    var dataRows = items
      .map(function (d) {
        var actions = "";
        if (root.can("system:dict:edit")) {
          actions += '<button type="button" class="btn-link" data-act="edit-data" data-id="' + esc(d.dict_code) + '">' + esc(t("edit")) + "</button>";
        }
        if (root.can("system:dict:delete")) {
          actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete-data" data-id="' + esc(d.dict_code) + '">' + esc(t("delete")) + "</button>";
        }
        return (
          "<tr>" +
          "<td>" + esc(d.dict_label) + "</td>" +
          '<td class="mono">' + esc(d.dict_value) + "</td>" +
          '<td class="num">' + esc(d.dict_sort) + "</td>" +
          '<td><span class="tag tag--muted">' + esc(d.list_class || "default") + "</span></td>" +
          "<td>" + esc(String(d.is_default) === "Y" ? t("defaultYes") : t("defaultNo")) + "</td>" +
          "<td>" + esc(d.remark || "—") + "</td>" +
          '<td class="actions-cell">' + (actions || "—") + "</td>" +
          "</tr>"
        );
      })
      .join("");

    container.innerHTML =
      pageHead(
        t("dictsTitle"),
        t("dictsDesc"),
        root.can("system:dict:add") ? '<button type="button" class="btn btn--primary" id="btn-new-dict-type">' + esc(t("newDictType")) + "</button>" : ""
      ) +
      '<div class="report-grid">' +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">' + esc(t("dictTypes")) + '</h2><span class="panel-note">' + esc(t("totalRecords", { n: types.length })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colDictName")) + "</th><th>" + esc(t("colDictType")) + '</th><th class="num">' + esc(t("colDataCount")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (typeRows || '<tr><td colspan="4" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div></section>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">' + esc(t("dictData")) + ' · <span class="mono">' + esc(dictState.selectedType || "—") + "</span></h2>" +
      (root.can("system:dict:add") ? '<button type="button" class="btn btn--sm btn--primary" id="btn-new-dict-data">' + esc(t("newDictData")) + "</button>" : "") +
      "</div>" +
      '<div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="dict-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(dictState.keyword) + '">' +
      '<button type="button" class="btn" id="dict-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="dict-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colDictLabel")) + "</th><th>" + esc(t("colDictValue")) + '</th><th class="num">' + esc(t("colDictSort")) + "</th><th>" + esc(t("colListClass")) + "</th><th>" + esc(t("colIsDefault")) + "</th><th>" + esc(t("colRemark")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (dataRows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div></section></div>";

    var newTypeBtn = container.querySelector("#btn-new-dict-type");
    if (newTypeBtn) newTypeBtn.addEventListener("click", function () { openDictTypeModal(null, reload); });
    var newDataBtn = container.querySelector("#btn-new-dict-data");
    if (newDataBtn) newDataBtn.addEventListener("click", function () {
      if (!dictState.selectedType) { root.toast(t("requiredField", { field: t("colDictType") }), "error"); return; }
      openDictDataModal(null, reload);
    });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var act = button.getAttribute("data-act");
        var id = button.getAttribute("data-id");
        var typeKey = button.getAttribute("data-type");
        try {
          if (act === "select") {
            dictState.selectedType = typeKey;
            dictState.keyword = "";
            dictState.page = 1;
            await reload();
          } else if (act === "edit-type") {
            var found = types.filter(function (x) { return String(x.dict_id) === String(id); })[0];
            openDictTypeModal(found, reload);
          } else if (act === "delete-type") {
            if (!(await root.confirm(t("confirmDeleteDictType"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/system/dicts/types/" + id);
            root.toast(t("dictTypeDeleted"), "success");
            if (String(id) === String((types.filter(function (x) { return x.dict_type === dictState.selectedType; })[0] || {}).dict_id)) dictState.selectedType = "";
            await reload();
          } else if (act === "edit-data") {
            var row = items.filter(function (x) { return String(x.dict_code) === String(id); })[0];
            openDictDataModal(row, reload);
          } else if (act === "delete-data") {
            if (!(await root.confirm(t("confirmDeleteDictData"), t("delete"), true))) return;
            await api("DELETE", "/api/v1/system/dicts/data/" + id);
            root.toast(t("dictDataDeleted"), "success");
            await reload();
          }
        } catch (error) {
          root.toast(t("opFailed", { msg: error.message }), "error");
        }
      });
    });
    var searchInput = container.querySelector("#dict-search");
    var doSearch = function () { dictState.keyword = searchInput.value.trim(); dictState.page = 1; reload(); };
    container.querySelector("#dict-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) { if (event.key === "Enter") doSearch(); });
    container.querySelector("#dict-reset-btn").addEventListener("click", function () { dictState.keyword = ""; dictState.page = 1; reload(); });
  }

  function openDictTypeModal(item, onDone) {
    var isEdit = !!item;
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formDictName"), '<input class="input" id="dt-name" value="' + esc(isEdit ? item.dict_name : "") + '">', { required: true }) +
      fieldHtml(t("formDictType"), '<input class="input" id="dt-type" value="' + esc(isEdit ? item.dict_type : "") + '" placeholder="erp_example_type">', { required: true, hint: isEdit ? t("formDictTypeHint") : "" }) +
      fieldHtml(t("formRemark"), '<input class="input" id="dt-remark" value="' + esc(isEdit ? item.remark || "" : "") + '">', { full: true }) +
      "</div>" +
      '<p class="modal-error" id="dt-error"></p>';
    root.openModal({
      title: isEdit ? t("editDictType") : t("newDictType"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "dt-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#dt-error");
            errEl.textContent = "";
            var payload = {
              dictName: h.body.querySelector("#dt-name").value.trim(),
              dictType: h.body.querySelector("#dt-type").value.trim(),
              remark: h.body.querySelector("#dt-remark").value.trim(),
            };
            if (!payload.dictName || !payload.dictType) { errEl.textContent = t("requiredField", { field: t("colDictName") + " / " + t("colDictType") }); return; }
            btn.disabled = true;
            try {
              var res;
              if (isEdit) res = await api("PUT", "/api/v1/system/dicts/types/" + item.dict_id, payload);
              else res = await api("POST", "/api/v1/system/dicts/types", payload);
              root.toast(t("dictTypeSaved"), "success");
              if (res && res.data && res.data.dict_type) dictState.selectedType = res.data.dict_type;
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  function openDictDataModal(item, onDone) {
    var isEdit = !!item;
    var listClasses = ["primary", "success", "info", "warning", "danger", "default"].map(function (v) { return { value: v, label: v }; });
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("colDictType"), '<input class="input" value="' + esc(isEdit ? item.dict_type : dictState.selectedType) + '" disabled>') +
      fieldHtml(t("formDictLabel"), '<input class="input" id="dd-label" value="' + esc(isEdit ? item.dict_label : "") + '">', { required: true }) +
      fieldHtml(t("formDictValue"), '<input class="input" id="dd-value" value="' + esc(isEdit ? item.dict_value : "") + '">', { required: true }) +
      fieldHtml(t("formDictSort"), '<input class="input input--num" id="dd-sort" inputmode="numeric" value="' + esc(isEdit ? item.dict_sort : "0") + '">') +
      fieldHtml(t("colListClass"), selectHtml("dd-class", listClasses, isEdit ? item.list_class || "default" : "default")) +
      fieldHtml(t("colIsDefault"), selectHtml("dd-default", [{ value: "N", label: t("defaultNo") }, { value: "Y", label: t("defaultYes") }], isEdit ? item.is_default || "N" : "N")) +
      fieldHtml(t("formRemark"), '<input class="input" id="dd-remark" value="' + esc(isEdit ? item.remark || "" : "") + '">', { full: true }) +
      "</div>" +
      '<p class="modal-error" id="dd-error"></p>';
    root.openModal({
      title: isEdit ? t("editDictData") : t("newDictData"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "dd-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#dd-error");
            errEl.textContent = "";
            var label = h.body.querySelector("#dd-label").value.trim();
            var value = h.body.querySelector("#dd-value").value.trim();
            if (!label || !value) { errEl.textContent = t("requiredField", { field: t("colDictLabel") + " / " + t("colDictValue") }); return; }
            var payload = {
              dictType: isEdit ? item.dict_type : dictState.selectedType,
              dictLabel: label,
              dictValue: value,
              dictSort: Number(h.body.querySelector("#dd-sort").value) || 0,
              listClass: h.body.querySelector("#dd-class").value,
              isDefault: h.body.querySelector("#dd-default").value,
              remark: h.body.querySelector("#dd-remark").value.trim(),
            };
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/system/dicts/data/" + item.dict_code, payload);
              else await api("POST", "/api/v1/system/dicts/data", payload);
              root.toast(t("dictDataSaved"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  // ==================== 参数管理 ====================
  var cfgState = { page: 1, keyword: "" };

  async function renderConfigs(container) {
    var body = await api("GET", "/api/v1/system/configs?page=" + cfgState.page + "&pageSize=15&keyword=" + encodeURIComponent(cfgState.keyword));
    var data = body.data || {};
    var items = Array.isArray(data.items) ? data.items : [];
    var total = Number(data.total) || 0;
    var pages = Math.max(1, Math.ceil(total / (Number(data.page_size) || 15)));
    if (items.length === 0 && total > 0 && cfgState.page > 1) { cfgState.page = 1; return renderConfigs(container); }
    var reload = function () { return renderConfigs(container); };

    var rows = items
      .map(function (c) {
        var actions = "";
        if (root.can("system:config:edit")) actions += '<button type="button" class="btn-link" data-act="edit" data-id="' + esc(c.config_id) + '">' + esc(t("edit")) + "</button>";
        if (root.can("system:config:delete")) actions += '<button type="button" class="btn-link btn-link--danger" data-act="delete" data-id="' + esc(c.config_id) + '">' + esc(t("delete")) + "</button>";
        return (
          "<tr>" +
          "<td>" + esc(c.config_name) + "</td>" +
          '<td class="mono">' + esc(c.config_key) + "</td>" +
          '<td class="mono">' + esc(c.config_value || "—") + "</td>" +
          '<td><span class="tag ' + (String(c.config_type) === "Y" ? "tag--info" : "tag--muted") + '">' + esc(String(c.config_type) === "Y" ? t("builtinYes") : t("builtinNo")) + "</span></td>" +
          "<td>" + esc(c.remark || "—") + "</td>" +
          '<td class="num">' + esc(root.formatDateTime(c.create_time)) + "</td>" +
          '<td class="actions-cell">' + (actions || "—") + "</td>" +
          "</tr>"
        );
      })
      .join("");

    container.innerHTML =
      pageHead(t("configsTitle"), t("configsDesc"), root.can("system:config:add") ? '<button type="button" class="btn btn--primary" id="btn-new-config">' + esc(t("newConfig")) + "</button>" : "") +
      '<section class="panel"><div class="toolbar"><div class="toolbar-group">' +
      '<input class="input input--search" id="cfg-search" placeholder="' + esc(t("searchPlaceholder")) + '" value="' + esc(cfgState.keyword) + '">' +
      '<button type="button" class="btn" id="cfg-search-btn">' + esc(t("search")) + "</button>" +
      '<button type="button" class="btn" id="cfg-reset-btn">' + esc(t("reset")) + "</button>" +
      '</div><span class="panel-note">' + esc(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr><th>' + esc(t("colConfigName")) + "</th><th>" + esc(t("colConfigKey")) + "</th><th>" + esc(t("colConfigValue")) + "</th><th>" + esc(t("colConfigType")) + "</th><th>" + esc(t("colRemark")) + '</th><th class="num">' + esc(t("colCreatedAt")) + "</th><th>" + esc(t("actions")) + "</th></tr></thead><tbody>" +
      (rows || '<tr><td colspan="7" class="empty">' + esc(t("noData")) + "</td></tr>") +
      "</tbody></table></div>" + pagerHtml("cfg", cfgState.page, pages, total) + "</section>";

    var newBtn = container.querySelector("#btn-new-config");
    if (newBtn) newBtn.addEventListener("click", function () { openConfigModal(null, reload); });
    var searchInput = container.querySelector("#cfg-search");
    var doSearch = function () { cfgState.keyword = searchInput.value.trim(); cfgState.page = 1; reload(); };
    container.querySelector("#cfg-search-btn").addEventListener("click", doSearch);
    searchInput.addEventListener("keydown", function (event) { if (event.key === "Enter") doSearch(); });
    container.querySelector("#cfg-reset-btn").addEventListener("click", function () { cfgState.keyword = ""; cfgState.page = 1; reload(); });
    container.querySelector("#cfg-prev").addEventListener("click", function () { if (cfgState.page > 1) { cfgState.page -= 1; reload(); } });
    container.querySelector("#cfg-next").addEventListener("click", function () { if (cfgState.page < pages) { cfgState.page += 1; reload(); } });
    Array.prototype.forEach.call(container.querySelectorAll("[data-act]"), function (button) {
      button.addEventListener("click", async function () {
        var cfg = items.filter(function (x) { return String(x.config_id) === String(button.getAttribute("data-id")); })[0];
        if (!cfg) return;
        if (button.getAttribute("data-act") === "edit") {
          openConfigModal(cfg, reload);
          return;
        }
        if (!(await root.confirm(t("confirmDeleteConfig"), t("delete"), true))) return;
        try {
          await api("DELETE", "/api/v1/system/configs/" + cfg.config_id);
          root.toast(t("configDeleted"), "success");
          await reload();
        } catch (error) { root.toast(t("opFailed", { msg: error.message }), "error"); }
      });
    });
  }

  function openConfigModal(item, onDone) {
    var isEdit = !!item;
    var bodyHtml =
      '<div class="form-grid">' +
      fieldHtml(t("formConfigName"), '<input class="input" id="cfg-name" value="' + esc(isEdit ? item.config_name : "") + '">', { required: true }) +
      fieldHtml(t("formConfigKey"), '<input class="input" id="cfg-key" value="' + esc(isEdit ? item.config_key : "") + '" placeholder="system.example.key">', { required: true }) +
      fieldHtml(t("formConfigValue"), '<input class="input" id="cfg-value" value="' + esc(isEdit ? item.config_value || "" : "") + '">', { full: true }) +
      fieldHtml(t("colConfigType"), selectHtml("cfg-type", [{ value: "N", label: t("builtinNo") }, { value: "Y", label: t("builtinYes") }], isEdit ? item.config_type || "N" : "N")) +
      fieldHtml(t("formRemark"), '<input class="input" id="cfg-remark" value="' + esc(isEdit ? item.remark || "" : "") + '">') +
      "</div>" +
      '<p class="modal-error" id="cfg-error"></p>';
    root.openModal({
      title: isEdit ? t("editConfig") : t("newConfig"),
      body: bodyHtml,
      footer: [
        { label: t("cancel"), onClick: function (h) { h.close(); } },
        {
          label: t("save"),
          kind: "primary",
          id: "cfg-save",
          onClick: async function (h, btn) {
            var errEl = h.body.querySelector("#cfg-error");
            errEl.textContent = "";
            var payload = {
              configName: h.body.querySelector("#cfg-name").value.trim(),
              configKey: h.body.querySelector("#cfg-key").value.trim(),
              configValue: h.body.querySelector("#cfg-value").value.trim(),
              configType: h.body.querySelector("#cfg-type").value,
              remark: h.body.querySelector("#cfg-remark").value.trim(),
            };
            if (!payload.configName || !payload.configKey) { errEl.textContent = t("requiredField", { field: t("colConfigName") + " / " + t("colConfigKey") }); return; }
            btn.disabled = true;
            try {
              if (isEdit) await api("PUT", "/api/v1/system/configs/" + item.config_id, payload);
              else await api("POST", "/api/v1/system/configs", payload);
              root.toast(t("configSaved"), "success");
              h.close();
              await onDone();
            } catch (error) { errEl.textContent = error.message; } finally { btn.disabled = false; }
          },
        },
      ],
    });
  }

  root.registerPage("system/users", renderUsers);
  root.registerPage("system/roles", renderRoles);
  root.registerPage("system/menus", renderMenus);
  root.registerPage("system/translations", renderTranslations);
  root.registerPage("system/logs", renderLogs);
  root.registerPage("system/dicts", renderDicts);
  root.registerPage("system/configs", renderConfigs);
})();
