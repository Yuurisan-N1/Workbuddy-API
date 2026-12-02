#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

BIN="target/release/workbuddybridge-bot"

build() {
  cargo build --release 2>/dev/null
}

case "${1:-run}" in
  build)  build ;;
  run)    [[ -x "$BIN" ]] || build ; exec "$BIN" run ;;
  keys)   [[ -x "$BIN" ]] || build ; exec "$BIN" key "${@:2}" ;;
  login)  [[ -x "$BIN" ]] || build ; exec "$BIN" login-url ;;
  login-poll) [[ -x "$BIN" ]] || build ; exec "$BIN" login-poll ;;
  probe)  [[ -x "$BIN" ]] || build ; "$BIN" key list ;;
  bg)     [[ -x "$BIN" ]] || build ; nohup "$BIN" run > bridge.log 2>&1 & echo "started in background, log bridge.log" ;;
  screen) [[ -x "$BIN" ]] || build ; command -v screen >/dev/null && screen -S workbuddybridge "$BIN" run || echo "screen is not installed" ;;
  stop)   pkill -f "$BIN run" && echo "bridge stopped" || echo "no bridge process was running" ;;
  *)      echo "usage: ./run.sh build|run|keys|login|login-poll|probe|bg|screen|stop" ;;
esac
