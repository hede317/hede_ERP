(function () {
  "use strict";

  var API_BASE = window.HEDE_API_BASE || "http://127.0.0.1:8080";
  var TOKEN_KEY = "hede_access_token";

  var state = {
    token: "",
    user: null,
    routers: [],
    materials: null,
    orders: null,
    errors: {},
  };

  var app = document.getElementById("app");
  var boot = document.getElementById("boot");
  var nav = document.getElementById("nav");
  var content = document.getElementById("content");
  var pageTitle = document.getElementById("page-title");
  var userName = document.getElementById("user-name");
  var userSub = document.getElementById("user-sub");
  var avatar = document.getElementById("avatar");
  var logoutBtn = document.getElementById("logout-btn");
  var toast = document.getElementById("toast");
  var toastTimer = null;

  function showToast(message, kind) {
    toast.textContent = message;
    toast.className = "toast show" + (kind ? " toast--" + kind : "");
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(function () {
      toast.className = "toast";
    }, 2600);
  }

  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function getToken() {
    try {
      return window.sessionStorage.getItem(TOKEN_KEY) || "";
    } catch (error) {
      return "";
    }
  }

  function clearToken() {
    try {
      window.sessionStorage.removeItem(TOKEN_KEY);
    } catch (error) {
      // ignore
    }
  }

  function backToLogin() {
    clearToken();
    window.location.replace("index.html");
  }

  async function apiGet(path, withAuth) {
    var headers = {};
    if (withAuth && state.token) {
      headers.Authorization = "Bearer " + state.token;
    }
    var response = await fetch(API_BASE + path, { headers: headers });
    if (!response.ok) throw new Error("HTTP " + response.status);
    return response.json();
  }

  // ==================== 图标 ====================
  var ICONS = {
    dashboard:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7.5" height="7.5" rx="1.6"/><rect x="13.5" y="3" width="7.5" height="7.5" rx="1.6"/><rect x="3" y="13.5" width="7.5" height="7.5" rx="1.6"/><rect x="13.5" y="13.5" width="7.5" height="7.5" rx="1.6"/></svg>',
    material:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3 20 7.5v9L12 21l-8-4.5v-9L12 3Z"/><path d="M12 12 20 7.5M12 12v9M12 12 4 7.5"/></svg>',
    order:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M7 3h10a1 1 0 0 1 1 1v17l-3-2-3 2-3-2-3 2V4a1 1 0 0 1 1-1Z"/><path d="M9 8h6M9 12h6M9 16h4"/></svg>',
    system:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3.2"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.56V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.1-1.56 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.56-1H3a2 2 0 1 1 0-4h.09A1.7 1.7 0 0 0 4.6 9a1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.6h.08A1.7 1.7 0 0 0 10.6 3V3a2 2 0 1 1 4 0v.09A1.7 1.7 0 0 0 16.1 4.6a1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 20.4 9v.08a1.7 1.7 0 0 0 1.56 1.52H22a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1Z"/></svg>',
  };

  function iconFor(name) {
    return ICONS[name] || ICONS.dashboard;
  }

  // ==================== 状态映射 ====================
  var ORDER_STATUS = {
    DRAFT: { label: "草稿", cls: "tag--muted" },
    CONFIRMED: { label: "已确认", cls: "tag--ok" },
    CHECKED_OK: { label: "已确认", cls: "tag--ok" },
    CANCELLED: { label: "已取消", cls: "tag--danger" },
    CLOSED: { label: "已关闭", cls: "tag--warn" },
  };

  function orderTag(status) {
    var item = ORDER_STATUS[status] || { label: status || "未知", cls: "tag--muted" };
    return '<span class="tag ' + item.cls + '">' + escapeHtml(item.label) + "</span>";
  }

  function materialTag(status) {
    var normal = status === "0" || status === 0;
    return '<span class="tag ' + (normal ? "tag--ok" : "tag--muted") + '">' +
      (normal ? "正常" : "停用") + "</span>";
  }

  function formatTime(value) {
    if (!value) return "—";
    var date = new Date(value);
    if (isNaN(date.getTime())) return escapeHtml(value);
    var pad = function (n) { return n < 10 ? "0" + n : String(n); };
    return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate()) +
      " " + pad(date.getHours()) + ":" + pad(date.getMinutes());
  }

  function formatMoney(value) {
    var num = Number(value);
    if (!isFinite(num)) return "—";
    return "¥ " + num.toFixed(2);
  }

  // ==================== 数据加载 ====================
  async function loadUser() {
    var body = await apiGet("/system/user/getInfo", true);
    if (body.code === 401) {
      backToLogin();
      return false;
    }
    if (body.code !== 200 || !body.data || !body.data.user) {
      throw new Error(body.msg || "获取用户信息失败");
    }
    state.user = body.data.user;
    var name = state.user.nickName || state.user.userName || "用户";
    userName.textContent = name;
    userSub.textContent = "租户 " + (state.user.tenantId || "—") + " · " + (state.user.userName || "");
    avatar.textContent = name.slice(0, 1);
    return true;
  }

  async function loadRouters() {
    var body = await apiGet("/getRouters", true);
    if (body.code === 401) {
      backToLogin();
      return false;
    }
    state.routers = Array.isArray(body.data) ? body.data : [];
    return true;
  }

  async function loadMaterials() {
    if (state.materials) return state.materials;
    var body = await apiGet("/erp/bd/material/list?pageNum=1&pageSize=50", false);
    state.materials = {
      total: Number(body.total) || 0,
      rows: Array.isArray(body.rows) ? body.rows : [],
    };
    return state.materials;
  }

  async function loadOrders() {
    if (state.orders) return state.orders;
    var body = await apiGet("/erp/so/orderheader/list?pageNum=1&pageSize=50", false);
    state.orders = {
      total: Number(body.total) || 0,
      rows: Array.isArray(body.rows) ? body.rows : [],
    };
    return state.orders;
  }

  // ==================== 视图 ====================
  function currentRoute() {
    var hash = window.location.hash.replace(/^#/, "");
    if (!hash || hash === "/") return "/index";
    return hash;
  }

  function routeByPath(path) {
    for (var i = 0; i < state.routers.length; i++) {
      if (state.routers[i].path === path) return state.routers[i];
    }
    return state.routers[0] || null;
  }

  function renderNav(activePath) {
    nav.innerHTML = state.routers
      .map(function (item) {
        var meta = item.meta || {};
        var active = item.path === activePath ? " active" : "";
        var badge = "";
        if (item.component === "erp/material/index" && state.materials) {
          badge = '<span class="nav-badge">' + state.materials.total + "</span>";
        } else if (item.component === "erp/order/index" && state.orders) {
          badge = '<span class="nav-badge">' + state.orders.total + "</span>";
        }
        return (
          '<button type="button" class="nav-item' + active + '" data-path="' + escapeHtml(item.path) + '">' +
          '<span class="nav-icon">' + iconFor(meta.icon) + "</span>" +
          "<span>" + escapeHtml(meta.title || item.name) + "</span>" +
          badge +
          "</button>"
        );
      })
      .join("");
    Array.prototype.forEach.call(nav.querySelectorAll(".nav-item"), function (button) {
      button.addEventListener("click", function () {
        window.location.hash = "#" + button.getAttribute("data-path");
      });
    });
  }

  function renderDashboard() {
    var mTotal = state.materials ? state.materials.total : "—";
    var oTotal = state.orders ? state.orders.total : "—";
    var name = state.user ? state.user.nickName || state.user.userName : "用户";
    content.innerHTML =
      '<div class="page-head">' +
      "<div><h1>你好，" + escapeHtml(name) + "</h1>" +
      "<p>欢迎回到 hede-ERP 工作台。当前为 POC 演示环境，数据来自本地 PostgreSQL。</p></div>" +
      "</div>" +
      '<section class="stats">' +
      '<div class="stat"><div class="stat-label">物料总数</div><div class="stat-value" id="stat-material">' + escapeHtml(mTotal) + "</div>" +
      '<div class="stat-foot">来源 /erp/bd/material/list</div></div>' +
      '<div class="stat stat--cyan"><div class="stat-label">销售订单总数</div><div class="stat-value" id="stat-order">' + escapeHtml(oTotal) + "</div>" +
      '<div class="stat-foot">来源 /erp/so/orderheader/list</div></div>' +
      '<div class="stat stat--ok"><div class="stat-label">当前租户</div><div class="stat-value" style="font-size:20px">' +
      escapeHtml(state.user ? state.user.tenantId : "—") + "</div>" +
      '<div class="stat-foot">' + escapeHtml(state.user ? state.user.userName : "") + " · 角色 admin</div></div>" +
      "</section>" +
      '<section class="cards">' +
      '<button type="button" class="card-link" data-path="/erp/bd/material"><strong>物料管理</strong>' +
      "<span>查看物料编码、名称、规格与状态</span><em>进入物料列表 →</em></button>" +
      '<button type="button" class="card-link" data-path="/erp/so/orderheader"><strong>销售订单</strong>' +
      "<span>查看订单号、客户、金额与状态流转</span><em>进入销售订单 →</em></button>" +
      '<button type="button" class="card-link" data-path="/system"><strong>系统管理</strong>' +
      "<span>用户、角色、菜单、租户（POC 仅占位）</span><em>查看迁移状态 →</em></button>" +
      "</section>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">环境信息</h2>' +
      '<span class="panel-note">登录态由 /auth/login 签发</span></div>' +
      '<dl class="kv">' +
      "<dt>认证接口</dt><dd class=\"mono\">" + escapeHtml(API_BASE) + "</dd>" +
      "<dt>当前用户</dt><dd>" + escapeHtml(name) + "（" + escapeHtml(state.user ? state.user.userName : "") + "）</dd>" +
      "<dt>令牌存储</dt><dd>sessionStorage（关闭标签页即失效）</dd>" +
      "<dt>已加载菜单</dt><dd>" + state.routers.length + " 项（来自 /getRouters）</dd>" +
      "</dl></section>";

    Array.prototype.forEach.call(content.querySelectorAll(".card-link"), function (button) {
      button.addEventListener("click", function () {
        window.location.hash = "#" + button.getAttribute("data-path");
      });
    });
  }

  function renderMaterial() {
    var data = state.materials;
    if (!data) {
      content.innerHTML = '<div class="panel"><div class="empty">正在加载物料…</div></div>';
      return;
    }
    var rows = data.rows
      .map(function (row) {
        return (
          "<tr>" +
          '<td class="mono">' + escapeHtml(row.materialCode) + "</td>" +
          "<td>" + escapeHtml(row.materialName || "—") + "</td>" +
          "<td>" + escapeHtml(row.materialSpec || "—") + "</td>" +
          "<td>" + materialTag(row.status) + "</td>" +
          '<td class="num">' + formatMoney(row.referencePrice) + "</td>" +
          '<td class="num">' + escapeHtml(formatTime(row.createTime)) + "</td>" +
          "</tr>"
        );
      })
      .join("");
    content.innerHTML =
      '<div class="page-head"><div><h1>物料管理</h1>' +
      "<p>真实数据来自 Rust 后端 /erp/bd/material/list（只读展示，POC 未做新增/编辑表单）。</p></div></div>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">物料列表</h2>' +
      '<span class="panel-note">共 ' + data.total + " 条</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>物料编码</th><th>物料名称</th><th>规格</th><th>状态</th><th>参考价</th><th>创建时间</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="6" class="empty">暂无物料数据</td></tr>') +
      "</tbody></table></div></section>";
  }

  function renderOrder() {
    var data = state.orders;
    if (!data) {
      content.innerHTML = '<div class="panel"><div class="empty">正在加载销售订单…</div></div>';
      return;
    }
    var rows = data.rows
      .map(function (row) {
        return (
          "<tr>" +
          '<td class="mono">' + escapeHtml(row.soNo) + "</td>" +
          "<td>" + escapeHtml(row.clientName || "—") + "</td>" +
          "<td>" + orderTag(row.orderStatus) + "</td>" +
          "<td>" + escapeHtml(row.currency || "—") + "</td>" +
          '<td class="num">' + formatMoney(row.totalAmount) + "</td>" +
          '<td class="num">' + escapeHtml(formatTime(row.orderDate)) + "</td>" +
          "</tr>"
        );
      })
      .join("");
    content.innerHTML =
      '<div class="page-head"><div><h1>销售订单</h1>' +
      "<p>真实数据来自 Rust 后端 /erp/so/orderheader/list（只读展示，状态流转在接口层已实现）。</p></div></div>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">订单列表</h2>' +
      '<span class="panel-note">共 ' + data.total + " 条</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>订单号</th><th>客户</th><th>状态</th><th>币种</th><th>订单金额</th><th>下单时间</th>" +
      "</tr></thead><tbody>" +
      (rows || '<tr><td colspan="6" class="empty">暂无销售订单</td></tr>') +
      "</tbody></table></div></section>";
  }

  function renderSystem() {
    content.innerHTML =
      '<div class="page-head"><div><h1>系统管理</h1>' +
      "<p>用户 / 角色 / 菜单 / 租户管理尚未迁移到 Rust 后端，本页为占位。</p></div></div>" +
      '<section class="panel"><div class="placeholder">' +
      "<strong>该模块为 POC 占位页</strong>" +
      "登录认证与菜单骨架已接入；系统管理的增删改查、RBAC 权限与租户数据隔离仍在 P0/P1 清单中。" +
      "</div></section>";
  }

  async function render() {
    var path = currentRoute();
    var route = routeByPath(path);
    var component = route ? route.component : "dashboard/index";
    var title = route && route.meta ? route.meta.title : "工作台";
    pageTitle.textContent = title;
    renderNav(route ? route.path : path);

    if (component === "dashboard/index") {
      renderDashboard();
      await Promise.all([
        loadMaterials().catch(function () {}),
        loadOrders().catch(function () {}),
      ]);
      renderDashboard();
      renderNav(route ? route.path : path);
    } else if (component === "erp/material/index") {
      renderMaterial();
      try {
        await loadMaterials();
      } catch (error) {
        state.errors.materials = error.message;
      }
      renderMaterial();
      renderNav(route ? route.path : path);
    } else if (component === "erp/order/index") {
      renderOrder();
      try {
        await loadOrders();
      } catch (error) {
        state.errors.orders = error.message;
      }
      renderOrder();
      renderNav(route ? route.path : path);
    } else {
      renderSystem();
    }
  }

  // ==================== 退出登录 ====================
  logoutBtn.addEventListener("click", async function () {
    logoutBtn.disabled = true;
    try {
      await fetch(API_BASE + "/auth/logout", { method: "POST" });
    } catch (error) {
      // 后端不可用也允许本地退出
    }
    backToLogin();
  });

  window.addEventListener("hashchange", function () {
    render();
  });

  // ==================== 初始化 ====================
  async function boot_() {
    state.token = getToken();
    if (!state.token) {
      backToLogin();
      return;
    }
    try {
      var okUser = await loadUser();
      if (!okUser) return;
      var okRouters = await loadRouters();
      if (!okRouters) return;
      app.hidden = false;
      boot.hidden = true;
      await render();
    } catch (error) {
      showToast("无法连接认证服务：" + error.message, "error");
      boot.textContent = "加载工作台失败：" + error.message;
    }
  }

  boot_();
})();
