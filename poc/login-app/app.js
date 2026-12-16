(function () {
  "use strict";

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
    if (reducedMotion) {
      startCanvas();
    } else {
      resize();
    }
  });

  startCanvas();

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

  var captchaCode = document.getElementById("captcha-code");
  var captchaBox = document.getElementById("captcha-box");
  var captchaAlphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

  function refreshCaptcha() {
    var next = "";
    for (var i = 0; i < 4; i++) {
      next += captchaAlphabet.charAt(Math.floor(Math.random() * captchaAlphabet.length));
    }
    captchaCode.textContent = next;
  }

  captchaBox.addEventListener("click", function () {
    refreshCaptcha();
    document.getElementById("captcha").value = "";
    document.getElementById("captcha").focus();
  });

  var password = document.getElementById("password");
  var togglePassword = document.getElementById("toggle-password");

  togglePassword.addEventListener("click", function () {
    var reveal = password.type === "password";
    password.type = reveal ? "text" : "password";
    togglePassword.setAttribute("aria-label", reveal ? "隐藏密码" : "显示密码");
    togglePassword.style.color = reveal ? "#e8eef7" : "";
  });

  var form = document.getElementById("login-form");

  form.addEventListener("submit", function (event) {
    event.preventDefault();
    var tenant = document.getElementById("tenant").value;
    var username = document.getElementById("username").value.trim();
    var pwd = password.value;
    var captcha = document.getElementById("captcha").value.trim();

    if (!tenant) {
      showToast("请选择租户", "error");
      return;
    }
    if (!username) {
      showToast("请输入用户名 / 手机号", "error");
      document.getElementById("username").focus();
      return;
    }
    if (!pwd) {
      showToast("请输入密码", "error");
      password.focus();
      return;
    }
    if (!captcha) {
      showToast("请输入验证码", "error");
      document.getElementById("captcha").focus();
      return;
    }
    if (captcha.toUpperCase() !== captchaCode.textContent.toUpperCase()) {
      showToast("验证码不正确", "error");
      refreshCaptcha();
      document.getElementById("captcha").value = "";
      document.getElementById("captcha").focus();
      return;
    }

    showToast("校验通过：这是前端 POC，尚未连接真实登录后端", "success");
  });

  document.querySelectorAll(".social-btn").forEach(function (button) {
    button.addEventListener("click", function () {
      showToast("POC 未接入该登录方式", "error");
    });
  });
})();
