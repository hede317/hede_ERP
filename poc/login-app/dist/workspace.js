(function () {
  "use strict";

  // hede_ERP 前端工作台外壳：认证、六语言（含 RTL）、动态菜单路由、通用 UI 组件与基础页面。
  // 其余业务页面通过 hede_ERP.registerPage(component, fn) 注册（finance.js / tables.js）。
  var root = (window.hede_ERP = window.hede_ERP || {});
  var i18n = root.i18n;
  var t = function (key, vars) { return i18n.t(key, vars); };

  var API_BASE = window.HEDE_ERP_API_BASE || "http://127.0.0.1:8082";
  var TOKEN_KEY = "hede_ERP_access_token";

  root.apiBase = API_BASE;
  root.registerPage = registerPage;
  /// 按钮级权限：admin 返回 "*:*:*"；其他角色按角色菜单权限点判断。
  root.can = function (perm) {
    if (!perm) return true;
    var perms = state.permissions || [];
    return perms.indexOf("*:*:*") >= 0 || perms.indexOf(perm) >= 0;
  };

  var state = {
    token: "",
    user: null,
    permissions: [],
    routers: [],
    flat: {},
    groups: {},
    pages: {},
  };
  root.state = state;

  var app = document.getElementById("app");
  var boot = document.getElementById("boot");
  var nav = document.getElementById("nav");
  var content = document.getElementById("content");
  var pageTitle = document.getElementById("page-title");
  var userName = document.getElementById("user-name");
  var userSub = document.getElementById("user-sub");
  var avatar = document.getElementById("avatar");
  var logoutBtn = document.getElementById("logout-btn");
  var langSelect = document.getElementById("lang-select");
  var toast = document.getElementById("toast");
  var modalRoot = document.getElementById("modal-root");
  var toastTimer = null;

  // ==================== 基础工具 ====================
  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function showToast(message, kind) {
    toast.textContent = message;
    toast.className = "toast show" + (kind ? " toast--" + kind : "");
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(function () {
      toast.className = "toast";
    }, 2600);
  }

  /// 状态字典标签：后端 sys_i18n_entry(namespace=status) 以 prefix.VALUE 为键，经 loadEntries 合并进词典。
  function enumLabel(prefix, value) {
    if (value === null || value === undefined || value === "") return "—";
    var key = prefix + "." + value;
    var text = t(key);
    return text === key ? String(value) : text;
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

  function registerPage(component, fn) {
    state.pages[component] = fn;
  }

  function navigate(path) {
    var target = "#" + path;
    if (window.location.hash === target) {
      render();
    } else {
      window.location.hash = target;
    }
  }

  // ==================== API ====================
  // 后端 bigint 主键（雪花 ID）可能超过 JS 安全整数上限 2^53-1，JSON.parse 会丢精度导致
  // 编辑/过账/删除时 URL 中的 ID 被舍入。解析前把“字符串字面量之外的长整数”加引号转为字符串，
  // 既保证 ID 原样往返，又不受字段名限制（行数据、凭证、科目、通用表都适用）。
  function parseJsonPreserveBigInt(text) {
    var out = "";
    var i = 0;
    var n = text.length;
    var inString = false;
    while (i < n) {
      var ch = text.charAt(i);
      if (inString) {
        if (ch === "\\") {
          out += ch + text.charAt(i + 1);
          i += 2;
          continue;
        }
        if (ch === '"') inString = false;
        out += ch;
        i += 1;
        continue;
      }
      if (ch === '"') {
        inString = true;
        out += ch;
        i += 1;
        continue;
      }
      if (ch === "-" || (ch >= "0" && ch <= "9")) {
        var start = i;
        var j = i;
        if (text.charAt(j) === "-") j += 1;
        var digitsStart = j;
        while (j < n && text.charAt(j) >= "0" && text.charAt(j) <= "9") j += 1;
        var intDigits = j - digitsStart;
        var isFloat = false;
        if (text.charAt(j) === ".") {
          isFloat = true;
          j += 1;
          while (j < n && text.charAt(j) >= "0" && text.charAt(j) <= "9") j += 1;
        }
        if (text.charAt(j) === "e" || text.charAt(j) === "E") {
          isFloat = true;
          j += 1;
          if (text.charAt(j) === "+" || text.charAt(j) === "-") j += 1;
          while (j < n && text.charAt(j) >= "0" && text.charAt(j) <= "9") j += 1;
        }
        var token = text.slice(start, j);
        if (!isFloat && intDigits >= 16) out += '"' + token + '"';
        else out += token;
        i = j;
        continue;
      }
      out += ch;
      i += 1;
    }
    return JSON.parse(out);
  }

  root.parseJson = parseJsonPreserveBigInt;

  async function api(method, path, body, options) {
    options = options || {};
    var url = API_BASE + path;
    if (!/[?&]lang=/.test(url)) {
      url += (url.indexOf("?") >= 0 ? "&" : "?") + "lang=" + encodeURIComponent(i18n.current());
    }
    var headers = { "X-Locale": i18n.tag() };
    if (!options.noAuth && state.token) headers.Authorization = "Bearer " + state.token;
    if (body !== undefined) headers["Content-Type"] = "application/json";
    var response;
    try {
      response = await fetch(url, {
        method: method,
        headers: headers,
        body: body !== undefined ? JSON.stringify(body) : undefined,
      });
    } catch (error) {
      throw new Error(t("toastAuthDown"));
    }
    var data = null;
    try {
      var rawText = await response.text();
      data = rawText ? parseJsonPreserveBigInt(rawText) : null;
    } catch (error) {
      data = null;
    }
    if (response.status === 401 && !options.noAuth && state.token) {
      showToast(t("sessionExpired"), "error");
      window.setTimeout(backToLogin, 600);
      throw new Error(t("sessionExpired"));
    }
    if (!response.ok) {
      var msg = (data && (data.msg || data.error)) || "HTTP " + response.status;
      throw new Error(msg);
    }
    if (data && data.ok === false) {
      throw new Error(data.error || t("toastLoginFailed"));
    }
    return data;
  }

  root.api = api;
  root.getToken = getToken;
  root.escapeHtml = escapeHtml;
  root.toast = showToast;
  root.tEnum = enumLabel;
  root.navigate = navigate;

  // ==================== 图标 ====================
  var ICONS = {
    dashboard:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7.5" height="7.5" rx="1.6"/><rect x="13.5" y="3" width="7.5" height="7.5" rx="1.6"/><rect x="3" y="13.5" width="7.5" height="7.5" rx="1.6"/><rect x="13.5" y="13.5" width="7.5" height="7.5" rx="1.6"/></svg>',
    material:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3 20 7.5v9L12 21l-8-4.5v-9L12 3Z"/><path d="M12 12 20 7.5M12 12v9M12 12 4 7.5"/></svg>',
    order:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M7 3h10a1 1 0 0 1 1 1v17l-3-2-3 2-3-2-3 2V4a1 1 0 0 1 1-1Z"/><path d="M9 8h6M9 12h6M9 16h4"/></svg>',
    user:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="8" r="3.6"/><path d="M4.5 20c.7-3.5 3.7-5.5 7.5-5.5s6.8 2 7.5 5.5"/></svg>',
    warehouse:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M3 20V9.5L12 4l9 5.5V20"/><path d="M7 20v-6h10v6"/><path d="M7 17h10"/></svg>',
    finance:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="6" width="18" height="12" rx="2"/><circle cx="12" cy="12" r="2.5"/><path d="M7 9.5h.01M17 14.5h.01"/></svg>',
    system:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3.2"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.56V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.1-1.56 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.56-1H3a2 2 0 1 1 0-4h.09A1.7 1.7 0 0 0 4.6 9a1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.6h.08A1.7 1.7 0 0 0 10.6 3V3a2 2 0 1 1 4 0v.09A1.7 1.7 0 0 0 16.1 4.6a1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 20.4 9v.08a1.7 1.7 0 0 0 1.56 1.52H22a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1Z"/></svg>',
    tables:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M3 14h18M9 4v16"/></svg>',
    cart:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M3 4h2.2l2.3 11.2a1.5 1.5 0 0 0 1.5 1.2h8.6a1.5 1.5 0 0 0 1.5-1.2L21 8H6.2"/><circle cx="9.5" cy="20" r="1.2"/><circle cx="17.5" cy="20" r="1.2"/></svg>',
    factory:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M3 20V10l5 3V10l5 3V7l5 3v10H3Z"/><path d="M7 20v-4h3v4M14 20v-4h3v4"/></svg>',
    stock:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4 8.5 12 4l8 4.5v7L12 20l-8-4.5v-7Z"/><path d="M4 8.5 12 13l8-4.5M12 13v7"/><path d="M8 6.2l8 4.6"/></svg>',
    flow:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h10M4 12h16M4 17h7"/><circle cx="17" cy="7" r="2"/><circle cx="14" cy="17" r="2"/></svg>',
    invoice:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M6 3h12v18l-3-2-3 2-3-2-3 2V3Z"/><path d="M9 8h6M9 12h6M9 16h3"/></svg>',
    users:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="8" r="3.2"/><path d="M2.8 19c.6-3 3-4.8 6.2-4.8s5.6 1.8 6.2 4.8"/><path d="M16 5.2a3 3 0 0 1 0 5.6M17.6 14.6c2 .6 3.3 2.1 3.7 4.4"/></svg>',
    shield:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3 4.5 6v6c0 4.6 3.2 7.6 7.5 9 4.3-1.4 7.5-4.4 7.5-9V6L12 3Z"/><path d="m9 12 2 2 4-4"/></svg>',
    menu:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h16M4 12h16M4 18h16"/><circle cx="7" cy="6" r="0.6" fill="currentColor"/></svg>',
    translate:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h8M8 4v2M6 6c.9 2.8 2.8 4.8 6 6.4M11 6c-.9 3-3.2 6-7 8.2"/><path d="m13.5 20 3.3-8 3.2 8M14.8 17.4h4"/></svg>',
    log:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M6 3h9l3 3v15H6V3Z"/><path d="M9 9h6M9 13h6M9 17h4"/></svg>',
    book:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4 5.5A2.5 2.5 0 0 1 6.5 3H20v16H6.5A2.5 2.5 0 0 0 4 21.5v-16Z"/><path d="M4 19a2 2 0 0 1 2-2h14"/><path d="M9 7h7M9 11h5"/></svg>',
    sliders:
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0"/><circle cx="16" cy="6" r="2"/><circle cx="10" cy="12" r="2"/><circle cx="18" cy="18" r="2"/></svg>',
  };

  function iconFor(name) {
    return ICONS[name] || ICONS.dashboard;
  }

  root.icon = iconFor;

  // ==================== 弹窗组件 ====================
  function openModal(opts) {
    opts = opts || {};
    var backdrop = document.createElement("div");
    backdrop.className = "modal-backdrop";
    backdrop.setAttribute("role", "dialog");
    backdrop.setAttribute("aria-modal", "true");

    var modal = document.createElement("div");
    modal.className = "modal" + (opts.size === "lg" ? " modal--lg" : opts.size === "xl" ? " modal--xl" : "");

    var head = document.createElement("div");
    head.className = "modal-head";
    var title = document.createElement("h3");
    title.className = "modal-title";
    title.textContent = opts.title || "hede_ERP";
    var closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "modal-close";
    closeBtn.setAttribute("aria-label", t("close"));
    closeBtn.textContent = "×";
    head.appendChild(title);
    head.appendChild(closeBtn);

    var body = document.createElement("div");
    body.className = "modal-body";
    if (typeof opts.body === "string") body.innerHTML = opts.body;
    else if (opts.body) body.appendChild(opts.body);

    modal.appendChild(head);
    modal.appendChild(body);

    var closed = false;
    var handle = {
      root: backdrop,
      modal: modal,
      body: body,
      close: function (reason) {
        if (closed) return;
        closed = true;
        document.removeEventListener("keydown", onKey);
        if (backdrop.parentNode) backdrop.parentNode.removeChild(backdrop);
        if (opts.onClose) opts.onClose(reason);
      },
    };

    if (opts.footer && opts.footer.length) {
      var foot = document.createElement("div");
      foot.className = "modal-foot";
      opts.footer.forEach(function (item) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = "btn" + (item.kind ? " btn--" + item.kind : "");
        button.textContent = item.label;
        if (item.id) button.id = item.id;
        button.addEventListener("click", function () {
          if (item.onClick) item.onClick(handle, button);
        });
        foot.appendChild(button);
      });
      modal.appendChild(foot);
      handle.foot = foot;
    }

    backdrop.appendChild(modal);
    modalRoot.appendChild(backdrop);

    function onKey(event) {
      if (event.key === "Escape") handle.close("escape");
    }
    document.addEventListener("keydown", onKey);
    closeBtn.addEventListener("click", function () {
      handle.close("close");
    });
    backdrop.addEventListener("mousedown", function (event) {
      if (event.target === backdrop) handle.close("backdrop");
    });

    var focusable = modal.querySelector(".modal-body input, .modal-body select, .modal-body textarea");
    if (focusable) {
      try {
        focusable.focus();
      } catch (error) {
        // ignore
      }
    }
    return handle;
  }

  function confirmDialog(message, okLabel, danger) {
    return new Promise(function (resolve) {
      var settled = false;
      var modal = openModal({
        title: okLabel || "hede_ERP",
        body: '<p class="modal-msg">' + escapeHtml(message) + "</p>",
        footer: [
          {
            label: t("cancel"),
            onClick: function (handle) {
              handle.close("cancel");
            },
          },
          {
            label: okLabel || "OK",
            kind: danger ? "danger" : "primary",
            id: "modal-confirm-ok",
            onClick: function (handle) {
              settled = true;
              handle.close("ok");
              resolve(true);
            },
          },
        ],
        onClose: function () {
          if (!settled) resolve(false);
        },
      });
      return modal;
    });
  }

  root.openModal = openModal;
  root.confirm = confirmDialog;

  // ==================== 文本格式化 ====================
  root.formatMoney = function (value) {
    return i18n.formatMoney(value);
  };

  root.formatDateTime = function (value) {
    return i18n.formatDateTime(value);
  };

  root.formatDate = function (value) {
    if (!value) return "—";
    var text = String(value);
    if (text.length <= 10) return i18n.formatDate(text);
    return i18n.formatDateTime(text);
  };

  // ==================== 路由与菜单 ====================
  function buildRouteIndex() {
    state.flat = {};
    state.groups = {};
    (state.routers || []).forEach(function (top) {
      if (Array.isArray(top.children) && top.children.length) {
        state.groups[top.path] = {
          path: top.path,
          title: (top.meta && top.meta.title) || top.name || top.path,
          icon: (top.meta && top.meta.icon) || "dashboard",
          children: top.children,
        };
        top.children.forEach(function (child) {
          state.flat[child.path] = child;
        });
      } else {
        state.flat[top.path] = top;
      }
    });
  }

  function parentPathOf(path) {
    var keys = Object.keys(state.groups);
    for (var i = 0; i < keys.length; i++) {
      if (path.indexOf(keys[i] + "/") === 0) return keys[i];
    }
    return null;
  }

  function titleFor(path) {
    if (state.flat[path] && state.flat[path].meta) return state.flat[path].meta.title || path;
    var parent = parentPathOf(path);
    if (parent && state.groups[parent]) return state.groups[parent].title;
    return path;
  }

  root.titleFor = titleFor;

  function currentHashPath() {
    var raw = window.location.hash.replace(/^#/, "");
    if (!raw || raw === "/") return "/index";
    return raw.split("?")[0];
  }

  function resolveAliasTarget(clean) {
    var aliases = window.hede_ERP_ORIGINAL_ROUTES || {};
    var keyPath = clean.replace(/^\/+/, "");
    if (aliases[keyPath]) return aliases[keyPath];
    var bestKey = "";
    Object.keys(aliases).forEach(function (key) {
      if (keyPath.indexOf(key + "/") === 0 && key.length > bestKey.length) bestKey = key;
    });
    return bestKey ? aliases[bestKey] : "";
  }

  function resolveRoute() {
    var clean = currentHashPath();
    if (state.flat[clean]) {
      return Object.assign({}, state.flat[clean], { fullPath: clean, subPath: "" });
    }
    var best = null;
    Object.keys(state.flat).forEach(function (path) {
      if (clean.indexOf(path + "/") === 0 && (!best || path.length > best.length)) best = path;
    });
    if (best) {
      return Object.assign({}, state.flat[best], {
        fullPath: clean,
        subPath: decodeURIComponent(clean.slice(best.length + 1)),
      });
    }
    // 兼容原版 NexusERP 路径：例如 #/system/user、#/erp/wm/miscissue 直接跳到对应复刻页面
    var aliasTarget = resolveAliasTarget(clean);
    if (aliasTarget) {
      var target = aliasTarget;
      if (state.flat[target]) {
        return Object.assign({}, state.flat[target], { fullPath: target, subPath: "" });
      }
      var aliasBest = null;
      Object.keys(state.flat).forEach(function (path) {
        if (target.indexOf(path + "/") === 0 && (!aliasBest || path.length > aliasBest.length)) aliasBest = path;
      });
      if (aliasBest) {
        return Object.assign({}, state.flat[aliasBest], {
          fullPath: aliasTarget,
          subPath: decodeURIComponent(target.slice(aliasBest.length + 1)),
        });
      }
    }
    var fallback = state.flat["/index"] || (state.routers || [])[0] || null;
    return fallback ? Object.assign({}, fallback, { fullPath: fallback.path, subPath: "" }) : null;
  }

  root._resolveRoute = resolveRoute;

  function renderNav(activePath) {
    var html = (state.routers || [])
      .map(function (top) {
        var meta = top.meta || {};
        if (Array.isArray(top.children) && top.children.length) {
          var children = top.children
            .map(function (child) {
              var childMeta = child.meta || {};
              var active = child.path === activePath ? " active" : "";
              return (
                '<button type="button" class="nav-item nav-item--sub' + active + '" data-path="' + escapeHtml(child.path) + '">' +
                "<span>" + escapeHtml(childMeta.title || child.name || child.path) + "</span>" +
                "</button>"
              );
            })
            .join("");
          return (
            '<div class="nav-group">' +
            '<div class="nav-group-title"><span class="nav-icon">' + iconFor(meta.icon) + "</span><span>" + escapeHtml(meta.title || top.path) + "</span></div>" +
            children +
            "</div>"
          );
        }
        var active = top.path === activePath ? " active" : "";
        return (
          '<button type="button" class="nav-item' + active + '" data-path="' + escapeHtml(top.path) + '">' +
          '<span class="nav-icon">' + iconFor(meta.icon) + "</span>" +
          "<span>" + escapeHtml(meta.title || top.name || top.path) + "</span>" +
          "</button>"
        );
      })
      .join("");
    nav.innerHTML = html;
    Array.prototype.forEach.call(nav.querySelectorAll(".nav-item"), function (button) {
      button.addEventListener("click", function () {
        navigate(button.getAttribute("data-path"));
      });
    });
  }

  // ==================== 数据加载 ====================
  function applyShellTexts() {
    i18n.applyDocument();
    document.title = t("workspaceTitle");
    Array.prototype.forEach.call(document.querySelectorAll("[data-i18n]"), function (el) {
      el.textContent = t(el.getAttribute("data-i18n"));
    });
    Array.prototype.forEach.call(document.querySelectorAll("[data-i18n-aria-label]"), function (el) {
      el.setAttribute("aria-label", t(el.getAttribute("data-i18n-aria-label")));
    });
    Array.prototype.forEach.call(document.querySelectorAll("[data-i18n-placeholder]"), function (el) {
      el.setAttribute("placeholder", t(el.getAttribute("data-i18n-placeholder")));
    });
    nav.setAttribute("aria-label", t("mainNav"));
    logoutBtn.textContent = t("logout");
    boot.textContent = t("loadingWorkspace");
    if (langSelect) langSelect.value = i18n.current();
  }

  async function loadUser() {
    var body = await api("GET", "/system/user/getInfo");
    if (!body || body.code !== 200 || !body.data || !body.data.user) {
      throw new Error((body && body.msg) || t("loadWorkspaceFailed", { msg: "getInfo" }));
    }
    state.user = body.data.user;
    state.permissions = Array.isArray(body.data.permissions) ? body.data.permissions : [];
    var name = state.user.nickName || state.user.userName || "hede_ERP";
    userName.textContent = name;
    userSub.textContent = t("tenantTag", { id: state.user.tenantId || "—" }) + " · " + (state.user.userName || "");
    avatar.textContent = name.slice(0, 1);
  }

  async function loadRouters() {
    var body = await api("GET", "/getRouters");
    state.routers = Array.isArray(body.data) ? body.data : [];
    buildRouteIndex();
  }

  // ==================== 基础页面 ====================
  async function renderDashboard(container) {
    var results = await Promise.all([
      api("GET", "/erp/bd/material/list?pageNum=1&pageSize=1").catch(function () { return null; }),
      api("GET", "/erp/so/orderheader/list?pageNum=1&pageSize=1").catch(function () { return null; }),
      api("GET", "/api/v1/erp/fin/vouchers?page=1&pageSize=1").catch(function () { return null; }),
      api("GET", "/api/v1/erp/fin/receipts?page=1&pageSize=1").catch(function () { return null; }),
    ]);
    var materials = results[0] ? Number(results[0].total) || 0 : null;
    var orders = results[1] ? Number(results[1].total) || 0 : null;
    var vouchers = results[2] && results[2].data ? Number(results[2].data.total) || 0 : null;
    var receipts = results[3] && results[3].data ? Number(results[3].data.total) || 0 : null;
    var name = state.user ? state.user.nickName || state.user.userName : "hede_ERP";
    var locale = i18n.meta();
    var display = function (value) { return value === null ? "—" : escapeHtml(value); };
    var financeParent = parentPathOf("/fin/vouchers");
    var financeTitle = financeParent && state.groups[financeParent] ? state.groups[financeParent].title : t("vouchersTitle");
    var tablesParent = parentPathOf("/system/tables");
    var tablesTitle = tablesParent && state.groups[tablesParent] ? state.groups[tablesParent].title : "";

    container.innerHTML =
      '<div class="page-head"><div><h1>' + escapeHtml(t("greeting", { name: name })) + "</h1>" +
      "<p>" + escapeHtml(t("dashboardWelcome")) + "</p></div></div>" +
      '<section class="stats">' +
      '<div class="stat"><div class="stat-label">' + escapeHtml(t("statMaterials")) + '</div><div class="stat-value" id="stat-material">' + display(materials) + "</div>" +
      '<div class="stat-foot">/erp/bd/material/list</div></div>' +
      '<div class="stat stat--cyan"><div class="stat-label">' + escapeHtml(t("statOrders")) + '</div><div class="stat-value" id="stat-order">' + display(orders) + "</div>" +
      '<div class="stat-foot">/erp/so/orderheader/list</div></div>' +
      '<div class="stat stat--ok"><div class="stat-label">' + escapeHtml(t("statVouchers")) + '</div><div class="stat-value" id="stat-voucher">' + display(vouchers) + "</div>" +
      '<div class="stat-foot">/api/v1/erp/fin/vouchers</div></div>' +
      '<div class="stat stat--gold"><div class="stat-label">' + escapeHtml(t("statReceipts")) + '</div><div class="stat-value" id="stat-receipt">' + display(receipts) + "</div>" +
      '<div class="stat-foot">/api/v1/erp/fin/receipts</div></div>' +
      "</section>" +
      '<section class="cards">' +
      '<button type="button" class="card-link" data-path="/bd/material"><strong>' + escapeHtml(t("materialsTitle")) + "</strong>" +
      "<span>" + escapeHtml(t("cardMaterialsDesc")) + "</span><em>" + escapeHtml(t("cardGo")) + "</em></button>" +
      '<button type="button" class="card-link" data-path="/so/orderheader"><strong>' + escapeHtml(t("ordersTitle")) + "</strong>" +
      "<span>" + escapeHtml(t("cardOrdersDesc")) + "</span><em>" + escapeHtml(t("cardGo")) + "</em></button>" +
      '<button type="button" class="card-link" data-path="/fin/vouchers"><strong>' + escapeHtml(financeTitle) + "</strong>" +
      "<span>" + escapeHtml(t("cardFinanceDesc")) + "</span><em>" + escapeHtml(t("cardGo")) + "</em></button>" +
      '<button type="button" class="card-link" data-path="/system/tables"><strong>' + escapeHtml(t("tablesTitle")) + "</strong>" +
      "<span>" + escapeHtml(t("cardTablesDesc")) + "</span><em>" + escapeHtml(t("cardGo")) + "</em></button>" +
      "</section>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">' + escapeHtml(t("quickLinks")) + "</h2>" +
      '<span class="panel-note">' + escapeHtml(tablesTitle) + "</span></div>" +
      '<dl class="kv">' +
      "<dt>" + escapeHtml(t("envAuthApi")) + '</dt><dd class="mono">' + escapeHtml(API_BASE) + "</dd>" +
      "<dt>" + escapeHtml(t("envCurrentUser")) + "</dt><dd>" + escapeHtml(name) + "（" + escapeHtml(state.user ? state.user.userName : "") + "）</dd>" +
      "<dt>" + escapeHtml(t("envLocale")) + "</dt><dd>" + escapeHtml(locale.native + " · " + locale.tag + (locale.rtl ? " · RTL" : "")) + "</dd>" +
      "<dt>" + escapeHtml(t("envMenus")) + "</dt><dd>" + escapeHtml(t("envMenusValue", { n: Object.keys(state.flat).length })) + "</dd>" +
      "<dt>" + escapeHtml(t("envToken")) + "</dt><dd>" + escapeHtml(t("envTokenValue")) + "</dd>" +
      "</dl></section>";

    Array.prototype.forEach.call(container.querySelectorAll(".card-link"), function (button) {
      button.addEventListener("click", function () {
        navigate(button.getAttribute("data-path"));
      });
    });
  }

  async function renderMaterials(container) {
    var body = await api("GET", "/erp/bd/material/list?pageNum=1&pageSize=50");
    var rows = Array.isArray(body.rows) ? body.rows : [];
    var total = Number(body.total) || 0;
    var html = rows
      .map(function (row) {
        var normal = String(row.status) === "0";
        return (
          "<tr>" +
          '<td class="mono">' + escapeHtml(row.materialCode) + "</td>" +
          "<td>" + escapeHtml(row.materialName || "—") + "</td>" +
          "<td>" + escapeHtml(row.materialSpec || "—") + "</td>" +
          '<td><span class="tag ' + (normal ? "tag--ok" : "tag--muted") + '">' + escapeHtml(normal ? t("statusActive") : t("statusInactive")) + "</span></td>" +
          '<td class="num">' + escapeHtml(root.formatMoney(row.referencePrice)) + "</td>" +
          '<td class="num">' + escapeHtml(root.formatDateTime(row.createTime)) + "</td>" +
          "</tr>"
        );
      })
      .join("");
    container.innerHTML =
      '<div class="page-head"><div><h1>' + escapeHtml(t("materialsTitle")) + "</h1>" +
      "<p>" + escapeHtml(t("materialsDesc")) + "</p></div></div>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">' + escapeHtml(t("materialsTitle")) + "</h2>" +
      '<span class="panel-note">' + escapeHtml(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + escapeHtml(t("colMaterialCode")) + "</th><th>" + escapeHtml(t("colMaterialName")) + "</th><th>" + escapeHtml(t("colSpec")) +
      "</th><th>" + escapeHtml(t("colStatus")) + '</th><th class="num">' + escapeHtml(t("colReferencePrice")) + '</th><th class="num">' + escapeHtml(t("colCreatedAt")) + "</th>" +
      "</tr></thead><tbody>" +
      (html || '<tr><td colspan="6" class="empty">' + escapeHtml(t("noData")) + "</td></tr>") +
      "</tbody></table></div></section>";
  }

  var ORDER_TAG_CLASS = {
    DRAFT: "tag--muted",
    CONFIRMED: "tag--ok",
    CHECKED_OK: "tag--ok",
    APPROVED: "tag--ok",
    CANCELLED: "tag--danger",
    REJECTED: "tag--danger",
    CLOSED: "tag--warn",
  };

  async function renderOrders(container) {
    var body = await api("GET", "/erp/so/orderheader/list?pageNum=1&pageSize=50");
    var rows = Array.isArray(body.rows) ? body.rows : [];
    var total = Number(body.total) || 0;
    var canReserve = root.can ? root.can("wm:reservation:edit") : true;
    var html = rows
      .map(function (row) {
        var cls = ORDER_TAG_CLASS[row.orderStatus] || "tag--muted";
        return (
          "<tr>" +
          '<td class="mono">' + escapeHtml(row.soNo) + "</td>" +
          "<td>" + escapeHtml(row.clientName || "—") + "</td>" +
          '<td><span class="tag ' + cls + '">' + escapeHtml(enumLabel("order", row.orderStatus)) + "</span></td>" +
          "<td>" + escapeHtml(row.currency || "—") + "</td>" +
          '<td class="num">' + escapeHtml(root.formatMoney(row.totalAmount)) + "</td>" +
          '<td class="num">' + escapeHtml(root.formatDate(row.orderDate)) + "</td>" +
          (canReserve
            ? '<td class="actions-cell"><button type="button" class="btn-link" data-reserve="' + escapeHtml(row.soId) + '">' + escapeHtml(t("autoReserveBtn")) + "</button></td>"
            : "") +
          "</tr>"
        );
      })
      .join("");
    container.innerHTML =
      '<div class="page-head"><div><h1>' + escapeHtml(t("ordersTitle")) + "</h1>" +
      "<p>" + escapeHtml(t("ordersDesc")) + "</p></div></div>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">' + escapeHtml(t("ordersTitle")) + "</h2>" +
      '<span class="panel-note">' + escapeHtml(t("totalRecords", { n: total })) + "</span></div>" +
      '<div class="table-wrap"><table><thead><tr>' +
      "<th>" + escapeHtml(t("colOrderNo")) + "</th><th>" + escapeHtml(t("colCustomer")) + "</th><th>" + escapeHtml(t("colOrderStatus")) +
      "</th><th>" + escapeHtml(t("colCurrency")) + '</th><th class="num">' + escapeHtml(t("colTotalAmount")) + '</th><th class="num">' + escapeHtml(t("colOrderDate")) +
      "</th>" + (canReserve ? "<th>" + escapeHtml(t("actions")) + "</th>" : "") +
      "</tr></thead><tbody>" +
      (html || '<tr><td colspan="' + (canReserve ? 7 : 6) + '" class="empty">' + escapeHtml(t("noData")) + "</td></tr>") +
      "</tbody></table></div></section>";
    if (canReserve) {
      Array.prototype.forEach.call(container.querySelectorAll("[data-reserve]"), function (button) {
        button.addEventListener("click", async function () {
          var soId = button.getAttribute("data-reserve");
          if (!(await root.confirm(t("autoReserveConfirm"), t("autoReserveBtn")))) return;
          button.disabled = true;
          try {
            var result = await api("POST", "/api/v1/erp/wm/reservations/auto-reserve", { so_id: soId });
            var data = (result && result.data) || {};
            var shortfalls = Array.isArray(data.shortfalls) ? data.shortfalls.length : 0;
            if (shortfalls > 0) {
              root.toast(t("autoReservePartial", { n: data.createdCount || 0, qty: data.totalReserved || "0", shortage: shortfalls }), "success");
            } else {
              root.toast(t("autoReserveDone", { n: data.createdCount || 0, qty: data.totalReserved || "0" }), "success");
            }
          } catch (error) {
            root.toast(t("opFailed", { msg: error.message }), "error");
          } finally {
            button.disabled = false;
          }
        });
      });
    }
  }

  async function renderSystem(container) {
    var locales = i18n
      .localeList()
      .map(function (item) {
        return item.native + " (" + item.tag + (item.rtl ? ", RTL" : "") + ")";
      })
      .join(" · ");
    container.innerHTML =
      '<div class="page-head"><div><h1>' + escapeHtml(t("systemTitle")) + "</h1>" +
      "<p>" + escapeHtml(t("systemDesc")) + "</p></div></div>" +
      '<section class="panel"><div class="panel-head"><h2 class="panel-title">hede_ERP</h2>' +
      '<span class="panel-note">' + escapeHtml(i18n.tag()) + "</span></div>" +
      '<dl class="kv">' +
      "<dt>" + escapeHtml(t("sysApiBase")) + '</dt><dd class="mono">' + escapeHtml(API_BASE) + "</dd>" +
      "<dt>" + escapeHtml(t("sysLocaleList")) + "</dt><dd>" + escapeHtml(locales) + "</dd>" +
      "<dt>" + escapeHtml(t("sysModules")) + "</dt><dd>" + escapeHtml(t("sysModulesValue")) + "</dd>" +
      "<dt>" + escapeHtml(t("sysPending")) + "</dt><dd>" + escapeHtml(t("sysPendingValue")) + "</dd>" +
      "<dt>" + escapeHtml(t("sysNote")) + "</dt><dd>" + escapeHtml(t("sysNoteValue")) + "</dd>" +
      "</dl></section>";
  }

  registerPage("dashboard/index", renderDashboard);
  registerPage("erp/material/index", renderMaterials);
  registerPage("erp/order/index", renderOrders);
  registerPage("system/index", renderSystem);

  // ==================== 渲染 ====================
  function renderError(container, error) {
    container.innerHTML =
      '<section class="panel"><div class="placeholder"><strong>' +
      escapeHtml(t("opFailed", { msg: error && error.message ? error.message : String(error || "") })) +
      "</strong></div></section>";
  }

  async function render() {
    var route = resolveRoute();
    var component = route && route.component ? route.component : "dashboard/index";
    var title = route && route.meta ? route.meta.title : "hede_ERP";
    pageTitle.textContent = title || "hede_ERP";
    renderNav(route ? route.path : "/index");

    var pageEl = document.createElement("div");
    pageEl.className = "page";
    pageEl.innerHTML = '<section class="panel"><div class="empty">' + escapeHtml(t("loading")) + "</div></section>";
    content.textContent = "";
    content.appendChild(pageEl);

    var fn = state.pages[component];
    if (!fn && component.indexOf("generic/") === 0 && root.tablesPage) {
      fn = function (el, r) {
        return root.tablesPage(el, r, component.slice("generic/".length));
      };
    }
    if (!fn) {
      pageEl.innerHTML =
        '<section class="panel"><div class="placeholder"><strong>' + escapeHtml(component) + "</strong>" + escapeHtml(t("sysNoteValue")) + "</div></section>";
      return;
    }
    try {
      await fn(pageEl, route);
    } catch (error) {
      renderError(pageEl, error);
    }
  }

  root.rerender = render;
  root._render = render;

  // ==================== 退出登录 ====================
  logoutBtn.addEventListener("click", async function () {
    logoutBtn.disabled = true;
    try {
      var logoutHeaders = {};
      if (state.token) logoutHeaders.Authorization = "Bearer " + state.token;
      await fetch(API_BASE + "/auth/logout", { method: "POST", headers: logoutHeaders });
    } catch (error) {
      // 后端不可用也允许本地退出
    }
    backToLogin();
  });

  // ==================== Day 15：全局搜索（顶栏，后端按模块权限 + 角色菜单过滤） ====================
  var searchInput = document.getElementById("global-search-input");
  var searchResults = document.getElementById("global-search-results");
  var searchTimer = null;
  var searchSeq = 0;

  function findMenuPath(parts) {
    var keys = Object.keys(state.flat || {});
    for (var i = 0; i < keys.length; i++) {
      var path = keys[i];
      for (var j = 0; j < parts.length; j++) {
        if (path.indexOf(parts[j]) >= 0) return path;
      }
    }
    return "";
  }

  function searchRowHtml(group, row) {
    var code = "";
    var title = "";
    var sub = "";
    var path = "";
    if (group === "materials") {
      code = row.material_code || "";
      title = row.material_name || code;
      sub = row.material_spec || "";
      path = state.flat["/bd/material"] ? "/bd/material" : findMenuPath(["material"]);
    } else if (group === "clients") {
      code = row.client_code || "";
      title = row.client_name || code;
      path = findMenuPath(["/bd/client", "client"]);
    } else if (group === "salesOrders") {
      code = row.so_no || "";
      title = row.client_name || "";
      sub = row.order_status ? enumLabel("order", row.order_status) : "";
      path = findMenuPath(["orderheader", "order/index"]);
    } else if (group === "workOrders") {
      code = row.wo_no || "";
      title = row.material_name || "";
      sub = row.wo_status ? enumLabel("status", row.wo_status) : "";
      path = findMenuPath(["work-order", "work_order"]);
    } else if (group === "menus") {
      title = row.menu_name || row.path || "";
      sub = row.path || "";
      path = row.path && state.flat[row.path] && row.menu_type === "C" ? row.path : "";
    }
    var left =
      "<span>" + (code ? '<span class="search-item-code">' + escapeHtml(code) + "</span>" : "") + escapeHtml(title) + "</span>" +
      (sub ? '<span class="search-item-sub">' + escapeHtml(sub) + "</span>" : "");
    if (path) {
      return '<button type="button" class="search-item" data-path="' + escapeHtml(path) + '">' + left + "</button>";
    }
    return '<div class="search-item">' + left + "</div>";
  }

  async function runGlobalSearch(keyword) {
    var seq = ++searchSeq;
    if (!keyword) {
      searchResults.hidden = true;
      searchResults.innerHTML = "";
      return;
    }
    try {
      var body = await api("GET", "/api/v1/search?keyword=" + encodeURIComponent(keyword) + "&limit=5");
      if (seq !== searchSeq) return;
      var groups = (body && body.data && body.data.groups) || {};
      var html = "";
      [
        ["materials", "globalSearchGroupMaterials"],
        ["clients", "globalSearchGroupClients"],
        ["salesOrders", "globalSearchGroupSalesOrders"],
        ["workOrders", "globalSearchGroupWorkOrders"],
        ["menus", "globalSearchGroupMenus"],
      ].forEach(function (pair) {
        var items = Array.isArray(groups[pair[0]]) ? groups[pair[0]] : [];
        if (!items.length) return;
        html +=
          '<div class="search-group" data-group="' + pair[0] + '"><div class="search-group-title">' + escapeHtml(t(pair[1])) + "</div>" +
          items.map(function (row) { return searchRowHtml(pair[0], row); }).join("") +
          "</div>";
      });
      if (!html) html = '<div class="search-empty">' + escapeHtml(t("globalSearchEmpty")) + "</div>";
      searchResults.innerHTML = html;
      searchResults.hidden = false;
      Array.prototype.forEach.call(searchResults.querySelectorAll("button[data-path]"), function (button) {
        button.addEventListener("click", function () {
          searchResults.hidden = true;
          searchInput.value = "";
          navigate(button.getAttribute("data-path"));
        });
      });
    } catch (error) {
      if (seq !== searchSeq) return;
      searchResults.innerHTML = '<div class="search-empty">' + escapeHtml(t("opFailed", { msg: error.message })) + "</div>";
      searchResults.hidden = false;
    }
  }

  if (searchInput && searchResults) {
    searchInput.addEventListener("input", function () {
      window.clearTimeout(searchTimer);
      var keyword = searchInput.value.trim();
      searchTimer = window.setTimeout(function () { runGlobalSearch(keyword); }, 200);
    });
    searchInput.addEventListener("keydown", function (event) {
      if (event.key === "Enter") {
        window.clearTimeout(searchTimer);
        runGlobalSearch(searchInput.value.trim());
      } else if (event.key === "Escape") {
        searchResults.hidden = true;
      }
    });
    document.addEventListener("click", function (event) {
      var host = document.getElementById("global-search");
      if (host && !host.contains(event.target)) searchResults.hidden = true;
    });
  }

  if (langSelect) {
    var populateLocales = function () {
      langSelect.textContent = "";
      i18n.localeList().forEach(function (item) {
        var option = document.createElement("option");
        option.value = item.code;
        option.textContent = item.native;
        langSelect.appendChild(option);
      });
      langSelect.value = i18n.current();
    };
    populateLocales();
    langSelect.addEventListener("change", async function () {
      i18n.setLocale(langSelect.value);
      i18n.applyDocument();
      // 多语言特色：语言偏好持久化到当前用户（下次登录自动以该语言进入）
      api("PUT", "/api/v1/system/profile/language", { lang: i18n.tag() }).catch(function () {});
      await Promise.all([
        i18n.loadEntries(API_BASE, "status").catch(function () {}),
        loadRouters().catch(function () {}),
      ]);
      applyShellTexts();
      await render();
    });
  }

  window.addEventListener("hashchange", function () {
    render();
  });

  // ==================== 初始化 ====================
  async function start() {
    state.token = getToken();
    if (!state.token) {
      backToLogin();
      return;
    }
    applyShellTexts();
    try {
      await loadUser();
      // 多语言特色：如果用户保存过语言偏好，进入工作台时自动应用
      if (state.user && state.user.lang && i18n.current() !== (i18n.meta(state.user.lang) || {}).code) {
        i18n.setLocale(state.user.lang);
        applyShellTexts();
      }
      await Promise.all([
        i18n.loadEntries(API_BASE, "status").catch(function () {}),
        loadRouters(),
      ]);
      if (!window.location.hash || window.location.hash === "#" || window.location.hash === "#/") {
        try {
          window.history.replaceState(null, "", "#/index");
        } catch (error) {
          window.location.hash = "#/index";
        }
      }
      app.hidden = false;
      boot.hidden = true;
      await render();
    } catch (error) {
      showToast(t("loadWorkspaceFailed", { msg: error.message }), "error");
      boot.textContent = t("loadWorkspaceFailed", { msg: error.message });
    }
  }

  start();
})();
