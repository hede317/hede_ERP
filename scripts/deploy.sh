#!/usr/bin/env bash
# hede_ERP 本地/单机部署脚本（构建后端、构建前端 dist、启动服务）。
# 用法：
#   ./scripts/deploy.sh build      # 仅构建
#   ./scripts/deploy.sh start      # 构建并后台启动（默认端口 8082 / 8100）
#   ./scripts/deploy.sh stop       # 停止本脚本启动的进程
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RUN_DIR="${HEDE_ERP_RUN_DIR:-$ROOT/.run}"
LOG_DIR="${HEDE_ERP_LOG_DIR:-/tmp/hede_ERP}"
mkdir -p "$RUN_DIR" "$LOG_DIR"
DATABASE_URL="${DATABASE_URL:-postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP}"
BIND_ADDR="${BIND_ADDR:-127.0.0.1:8082}"
FRONTEND_PORT="${FRONTEND_PORT:-8100}"
JWT_SECRET="${HEDE_ERP_JWT_SECRET:-change-me-in-production}"
export DATABASE_URL BIND_ADDR

build() {
  echo "[deploy] building backend..."
  (cd "$ROOT/backend" && cargo build --release)
  echo "[deploy] building frontend..."
  (cd "$ROOT/poc/login-app" && node build.mjs)
}

start() {
  build
  echo "[deploy] starting backend on $BIND_ADDR"
  (cd "$ROOT/backend" && HEDE_ERP_JWT_SECRET="$JWT_SECRET" nohup ./target/release/hede_ERP_server >"$LOG_DIR/backend.log" 2>&1 & echo $! >"$RUN_DIR/backend.pid")
  echo "[deploy] starting frontend on 127.0.0.1:$FRONTEND_PORT"
  (cd "$ROOT/poc/login-app" && nohup python3 -m http.server "$FRONTEND_PORT" --bind 127.0.0.1 --dir dist >"$LOG_DIR/frontend.log" 2>&1 & echo $! >"$RUN_DIR/frontend.pid")
  for i in $(seq 1 60); do
    if curl -s -m 2 "http://$BIND_ADDR/health" >/dev/null 2>&1; then echo "[deploy] backend healthy: http://$BIND_ADDR/health"; break; fi
    sleep 0.5
  done
  echo "[deploy] frontend: http://127.0.0.1:$FRONTEND_PORT  (logs: $LOG_DIR)"
  echo "[deploy] demo accounts: admin/buyer/keeper/finance/translator (password admin123, tenant 000000) — replace before production"
}

stop() {
  for name in backend frontend; do
    if [ -f "$RUN_DIR/$name.pid" ]; then kill "$(cat "$RUN_DIR/$name.pid")" 2>/dev/null || true; rm -f "$RUN_DIR/$name.pid"; echo "[deploy] stopped $name"; fi
  done
}

case "${1:-start}" in
  build) build ;;
  start) start ;;
  stop) stop ;;
  *) echo "usage: $0 {build|start|stop}"; exit 1 ;;
esac
