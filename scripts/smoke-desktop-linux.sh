#!/usr/bin/env bash
# Exercise the shipped desktop renderer without touching the user's session.
set -euo pipefail
report_count=
if [[ ${1:-} == --report ]]; then
  report_count=${2:-}
  if [[ ! $report_count =~ ^([1-9]|[12][0-9]|30)$ ]]; then
    echo "Use --report with 1–30 measured launches." >&2
    exit 2
  fi
  shift 2
  command -v python3 >/dev/null || { echo "Report mode requires Python 3" >&2; exit 2; }
fi
if [[ $# != 1 || ! -x $1 || -d $1 ]]; then
  echo "Usage: $0 [--report launches] path/to/release/ochre-desktop" >&2
  exit 2
fi
game=$(realpath -- "$1")
for tool in sway swaymsg timeout; do
  command -v "$tool" >/dev/null || { echo "Missing tool: $tool" >&2; exit 2; }
done

work=$(mktemp -d)
compositor=
cleanup() {
  local status=$?
  trap - EXIT
  if [[ -n $compositor ]]; then
    kill "$compositor" 2>/dev/null || :
    wait "$compositor" 2>/dev/null || :
  fi
  if (( status != 0 )); then
    for log in game compositor; do
      if [[ -f $work/$log.log ]]; then
        echo "--- $log ---" >&2
        tail -n 60 "$work/$log.log" >&2
      fi
    done
  fi
  rm -rf -- "$work"
  return "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET SWAYSOCK DBUS_SESSION_BUS_ADDRESS
export XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/config"
export XDG_DATA_HOME="$work/data" XDG_CACHE_HOME="$work/cache"
mkdir -m 700 -- "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
printf '%s\n' 'xwayland disable' 'output HEADLESS-1 mode 1280x720' >"$work/sway.conf"
WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=1 WLR_RENDERER=pixman   sway -c "$work/sway.conf" >"$work/compositor.log" 2>&1 &
compositor=$!

shopt -s nullglob
for ((i=0; i<100; i++)); do
  kill -0 "$compositor" 2>/dev/null || { echo "Sway exited during startup" >&2; exit 1; }
  outputs=("$XDG_RUNTIME_DIR"/wayland-*)
  sockets=("$XDG_RUNTIME_DIR"/sway-ipc.*.sock)
  for output in "${outputs[@]}"; do
    if [[ -S $output && ${#sockets[@]} == 1 ]] &&
      swaymsg -s "${sockets[0]}" -t get_outputs >/dev/null 2>&1; then
      export WAYLAND_DISPLAY="${output##*/}"
      break 2
    fi
  done
  sleep 0.05
done
[[ -n ${WAYLAND_DISPLAY:-} ]] || { echo "Private Wayland compositor did not become ready" >&2; exit 1; }

WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=1 timeout -k 2s 20s "$game" --smoke >"$work/game.log" 2>&1
if ! grep -Fqx 'desktop smoke: presented one frame' "$work/game.log"; then
  echo "Desktop exited without the first-frame confirmation" >&2
  exit 1
fi
if [[ -n $(find "$XDG_DATA_HOME" -mindepth 1 -print -quit) ]]; then
  echo "Smoke unexpectedly wrote to the game data directory" >&2
  exit 1
fi

if [[ -n $report_count ]]; then
  WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=1 \
    python3 -I "$(dirname -- "$0")/desktop-launch-report.py" "$game" "$report_count"
else
  echo "desktop smoke: presented one frame"
fi
