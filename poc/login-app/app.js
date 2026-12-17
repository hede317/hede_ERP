(function () {
  "use strict";

  var API_BASE = window.HEDE_API_BASE || "http://127.0.0.1:8080";
  var STORAGE_TENANT = "hede_tenantId";
  var STORAGE_USERNAME = "hede_username";
  var STORAGE_REMEMBER = "hede_rememberMe";

  // ==================== 背景网络动画 ====================
  var canvas = document.getElementById("network-bg");
  var ctx = canvas.getContext("2d");
  var reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var nodes = [];
  var width = 0;
  var height = 0;
  var dpr = 1;
  var rafId = null;

  function resize() {
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    width = window.innerWidth;
    height = window.innerHeight;
    canvas.width = Math.floor(width * dpr);
    canvas.height = Math.floor(height * dpr);
    canvas.style.width = width + "px";
    canvas.style.height = height + "px";
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    seedNodes();
  }

  function seedNodes() {
    var count = Math.max(24, Math.min(70, Math.floor((width * height) / 26000)));
    nodes = [];
    for (var i = 0; i < count; i++) {
      nodes.push({
        x: Math.random() * width,
        y: Math.random() * height,
        vx: (Math.random() - 0.5) * 0.22,
        vy: (Math.random() - 0.5) * 0.22,
        r: 1 + Math.random() * 1.4,
        hue: Math.random() > 0.72 ? "cyan" : "blue"
      });
    }
  }

  function step() {
    ctx.clearRect(0, 0, width, height);
    for (var i = 0; i < nodes.length; i++) {
      var n = nodes[i];
      n.x += n.vx;
      n.y += n.vy;
      if (n.x < -20) n.x = width + 20;
      if (n.x > width + 20) n.x = -20;
      if (n.y < -20) n.y = height + 20;
      if (n.y > height + 20) n.y = -20;
    }
    for (var a = 0; a < nodes.length; a++) {
      for (var b = a + 1; b < nodes.length; b++) {
        var dx = nodes[a].x - nodes[b].x;
        var dy = nodes[a].y - nodes[b].y;
        var dist = Math.sqrt(dx * dx + dy * dy);
        if (dist < 150) {
          var alpha = (1 - dist / 150) * 0.22;
          ctx.strokeStyle = "rgba(96, 165, 250, " + alpha.toFixed(3) + ")";
          ctx.lineWidth = 0.7;
          ctx.beginPath();
          ctx.moveTo(nodes[a].x, nodes[a].y);
          ctx.lineTo(nodes[b].x, nodes[b].y);
          ctx.stroke();
        }
      }
    }
    for (var k = 0; k < nodes.length; k++) {
      var node = nodes[k];
      ctx.beginPath();
      ctx.arc(node.x, node.y, node.r, 0, Math.PI * 2);
      ctx.fillStyle = node.hue === "cyan"
        ? "rgba(34, 211, 238, 0.72)"
        : "rgba(96, 165, 250, 0.68)";
      ctx.fill();
      ctx.beginPath();
      ctx.arc(node.x, node.y, node.r * 3.2, 0, Math.PI * 2);
      ctx.fillStyle = node.hue === "cyan"
        ? "rgba(34, 211, 238, 0.06)"
        : "rgba(96, 165, 250, 0.06)";
      ctx.fill();
    }
  }

  function loop() {
    step();
    rafId = window.requestAnimationFrame(loop);
  }

  function startCanvas() {
    resize();
    if (reducedMotion) {
      step();
      return;
    }
    if (rafId) window.cancelAnimationFrame(rafId);
    loop();
  }

  window.addEventListener("resize", function () {
    if (reducedMotion) startCanvas();
    else resize();
  });
  startCanvas();

  // ==================== Toast ====================
  var toast = document.getElementById("toast");
  var toastTimer = null;

  function showToast(message, type) {
    toast.textContent = message;
    toast.className = "toast show" + (type ? " toast--" + type : "");
    if (toastTimer) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(function () {
      toast.className = "toast";
    }, 2600);
  }

  // ==================== 元素 ====================
  var form = document.getElementById("login-form");
  var tenantSelect = document.getElementById("tenant");
  var usernameInput = document.getElementById("username");
  var password = document.getElementById("password");
  var rememberInput = document.getElementById("remember");
  var captchaInput = document.getElementById("captcha");
  var captchaBox = document.getElementById("captcha-box");
  var captchaImg = document.getElementById("captcha-img");
  var captchaCode = document.getElementById("captcha-code");
  var togglePassword = document.getElementById("toggle-password");
  var loginButton = form.querySelector(".login-btn");

  var captchaUuid = "";
  var captchaMode = "remote";
  var captchaAlphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

  function generateLocalCaptcha() {
    var next = "";
    for (var i = 0; i < 4; i++) {
      next += captchaAlphabet.charAt(Math.floor(Math.random() * captchaAlphabet.length));
    }
    return next;
  }

  function setLocalCaptcha() {
    captchaMode = "local";
    captchaUuid = "";
    captchaImg.hidden = true;
    captchaCode.hidden = false;
    captchaCode.textContent = generateLocalCaptcha();
  }

  // ==================== 验证码 ====================
  async function refreshCaptcha() {
    captchaInput.value = "";
    try {
      var response = await fetch(API_BASE + "/auth/code", { method: "GET" });
      if (!response.ok) throw new Error("HTTP " + response.status);
      var body = await response.json();
      var data = body && body.data ? body.data : {};
      if (body.code === 200 && data.captchaEnabled !== false && data.img) {
        captchaMode = "remote";
        captchaUuid = data.uuid || "";
        captchaImg.src = "data:image/gif;base64," + data.img;
        captchaImg.hidden = false;
        captchaCode.hidden = true;
        window.__hedeCaptchaDebug = data.debugCode || "";
        return;
      }
      setLocalCaptcha();
    } catch (error) {
      setLocalCaptcha();
    }
  }

  captchaBox.addEventListener("click", function () {
    refreshCaptcha().then(function () {
      captchaInput.focus();
    });
  });

  // ==================== 租户列表 ====================
  async function loadTenants() {
    try {
      var response = await fetch(API_BASE + "/auth/tenant/list", { method: "GET" });
      if (!response.ok) throw new Error("HTTP " + response.status);
      var body = await response.json();
      var data = body && body.data ? body.data : {};
      var list = Array.isArray(data.voList) ? data.voList : [];
      if (body.code === 200 && data.tenantEnabled !== false && list.length > 0) {
        tenantSelect.innerHTML = "";
        list.forEach(function (item) {
          var option = document.createElement("option");
          option.value = String(item.tenantId);
          option.textContent = item.companyName
            ? item.tenantId + " · " + item.companyName
            : String(item.tenantId);
          tenantSelect.appendChild(option);
        });
      }
    } catch (error) {
      // 后端不可用时保留 HTML 里的默认租户选项
    }
    applyRemembered();
  }

  // ==================== 记住我（只存租户与用户名，不存密码） ====================
  function applyRemembered() {
    var savedTenant = window.localStorage.getItem(STORAGE_TENANT);
    var savedUsername = window.localStorage.getItem(STORAGE_USERNAME);
    var savedRemember = window.localStorage.getItem(STORAGE_REMEMBER) === "true";
    if (savedTenant) {
      var hasOption = Array.prototype.some.call(tenantSelect.options, function (option) {
        return option.value === savedTenant;
      });
      if (hasOption) tenantSelect.value = savedTenant;
    }
    if (savedUsername) usernameInput.value = savedUsername;
    rememberInput.checked = savedRemember;
  }

  function persistRememberMe(tenantId, username) {
    if (rememberInput.checked) {
      window.localStorage.setItem(STORAGE_TENANT, tenantId);
      window.localStorage.setItem(STORAGE_USERNAME, username);
      window.localStorage.setItem(STORAGE_REMEMBER, "true");
    } else {
      window.localStorage.removeItem(STORAGE_TENANT);
      window.localStorage.removeItem(STORAGE_USERNAME);
      window.localStorage.removeItem(STORAGE_REMEMBER);
    }
  }

  // ==================== 密码显隐 ====================
  togglePassword.addEventListener("click", function () {
    var reveal = password.type === "password";
    password.type = reveal ? "text" : "password";
    togglePassword.setAttribute("aria-label", reveal ? "隐藏密码" : "显示密码");
    togglePassword.style.color = reveal ? "#e8eef7" : "";
  });

  // ==================== 提交登录 ====================
  form.addEventListener("submit", async function (event) {
    event.preventDefault();
    var tenant = tenantSelect.value;
    var username = usernameInput.value.trim();
    var pwd = password.value;
    var captcha = captchaInput.value.trim();

    if (!tenant) {
      showToast("请选择租户", "error");
      return;
    }
    if (!username) {
      showToast("请输入用户名 / 手机号", "error");
      usernameInput.focus();
      return;
    }
    if (!pwd) {
      showToast("请输入密码", "error");
      password.focus();
      return;
    }
    if (!captcha) {
      showToast("请输入验证码", "error");
      captchaInput.focus();
      return;
    }
    if (captchaMode === "local" && captcha.toUpperCase() !== captchaCode.textContent.toUpperCase()) {
      showToast("验证码不正确", "error");
      setLocalCaptcha();
      captchaInput.value = "";
      captchaInput.focus();
      return;
    }

    persistRememberMe(tenant, username);
    loginButton.disabled = true;
    loginButton.textContent = "登 录 中…";

    try {
      var response = await fetch(API_BASE + "/auth/login", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          tenantId: tenant,
          username: username,
          password: pwd,
          code: captcha,
          uuid: captchaUuid,
          clientId: "hede-erp-poc",
          grantType: "password"
        })
      });
      var body = await response.json().catch(function () {
        return null;
      });
      if (!body || body.code !== 200) {
        showToast((body && body.msg) || "登录失败", "error");
        await refreshCaptcha();
        return;
      }
      var token = body.data && body.data.access_token ? body.data.access_token : "";
      if (token) {
        try {
          window.sessionStorage.setItem("hede_access_token", token);
        } catch (error) {
          // 忽略存储失败
        }
      }
      var displayName = username;
      if (token) {
        try {
          var infoResponse = await fetch(API_BASE + "/system/user/getInfo", {
            headers: { Authorization: "Bearer " + token }
          });
          var infoBody = await infoResponse.json();
          if (infoBody.code === 200 && infoBody.data && infoBody.data.user) {
            displayName = infoBody.data.user.nickName || infoBody.data.user.userName || username;
          }
        } catch (error) {
          // 用户信息失败不影响登录成功提示
        }
      }
      showToast("登录成功，欢迎你，" + displayName, "success");
      window.setTimeout(function () {
        window.location.href = "workspace.html";
      }, 700);
    } catch (error) {
      showToast("无法连接认证服务，请确认 hede-ERP 后端已启动", "error");
      await refreshCaptcha();
    } finally {
      loginButton.disabled = false;
      loginButton.textContent = "登 录";
    }
  });

  document.querySelectorAll(".social-btn").forEach(function (button) {
    button.addEventListener("click", function () {
      showToast("POC 未接入该登录方式", "error");
    });
  });

  // ==================== 初始化 ====================
  refreshCaptcha();
  loadTenants();
})();
