#!/usr/bin/env bash
# Exercise the shipped desktop renderer without touching the user's session.
set -euo pipefail
report_count=
render_node=
resize=
palette=
focus=
target_hud=
input_timing=
pause_mode=
save_lifecycle=
backup=
require_render_node() {
  render_node=${1:-}
  if [[ ! $render_node =~ ^/dev/dri/renderD[0-9]+$ || ! -c $render_node || ! -r $render_node || ! -w $render_node ]]; then
    echo "Supply an accessible DRM render node, for example /dev/dri/renderD128." >&2
    exit 2
  fi
}
if [[ ${1:-} == --preview-backup ]]; then
  [[ $# == 3 && -f $2 ]] || { echo "Use --preview-backup FILE before the executable." >&2; exit 2; }
  backup=$(realpath -- "$2")
  shift 2
elif [[ ${1:-} == --palette-layout ]]; then
  palette=1
  shift
  for tool in python3 grim cc pkg-config; do
    command -v "$tool" >/dev/null || { echo "Palette layout check requires $tool." >&2; exit 2; }
  done
elif [[ ${1:-} == --resize ]]; then
  resize=1
  shift
  command -v jq >/dev/null || { echo "Resize mode requires jq." >&2; exit 2; }
elif [[ ${1:-} == --mouse-sensitivity ]]; then
  pause_mode=mouse-sensitivity
  shift
  for tool in cc pkg-config python3 grim; do
    command -v "$tool" >/dev/null || { echo "Mouse sensitivity check requires $tool." >&2; exit 2; }
  done
elif [[ ${1:-} == --live-backup ]]; then
  pause_mode=live-backup
  shift
  for tool in cc pkg-config python3 grim; do
    command -v "$tool" >/dev/null || { echo "Live backup check requires $tool." >&2; exit 2; }
  done
elif [[ ${1:-} == --save-lifecycle ]]; then
  save_lifecycle=1
  shift
  for tool in cc pkg-config python3; do
    command -v "$tool" >/dev/null || { echo "Desktop save checks require $tool." >&2; exit 2; }
  done
elif [[ ${1:-} == --pause-report || ${1:-} == --pause-buffers || ${1:-} == --pause-gpu || ${1:-} == --hardware-gl-frame-pacing || ${1:-} == --hardware-gl-walk-report || ${1:-} == --hardware-gl-edit-report ]]; then
  pause_mode=${1#--}
  shift
  if [[ $pause_mode == pause-gpu || $pause_mode == hardware-gl-frame-pacing || $pause_mode == hardware-gl-walk-report || $pause_mode == hardware-gl-edit-report ]]; then
    require_render_node "${1:-}"
    shift
  fi
  for tool in python3 cc pkg-config; do
    command -v "$tool" >/dev/null || { echo "Desktop pause and frame pacing checks require $tool." >&2; exit 2; }
  done
elif [[ ${1:-} == --focus-input || ${1:-} == --target-hud || ${1:-} == --input-timing || ${1:-} == --hardware-gl-input-timing ]]; then
  if [[ $1 == --focus-input || $1 == --target-hud ]]; then
    focus=1
    if [[ $1 == --target-hud ]]; then
      command -v grim >/dev/null || { echo "Target HUD mode requires grim." >&2; exit 2; }
      target_hud=1
    fi
    command -v foot >/dev/null || { echo "Focus input mode requires foot." >&2; exit 2; }
  else
    input_timing=1
    if [[ $1 == --hardware-gl-input-timing ]]; then
      require_render_node "${2:-}"
      shift
    fi
  fi
  shift
  for tool in python3 cc pkg-config; do
    command -v "$tool" >/dev/null || { echo "Desktop input checks require $tool." >&2; exit 2; }
  done
elif [[ ${1:-} == --report || ${1:-} == --hardware-gl-report ]]; then
  if [[ $1 == --hardware-gl-report ]]; then
    require_render_node "${2:-}"
    shift
  fi
  report_count=${2:-}
  if [[ ! $report_count =~ ^([1-9]|[12][0-9]|30)$ ]]; then
    echo "Use 1–30 measured launches." >&2
    exit 2
  fi
  shift 2
  command -v python3 >/dev/null || { echo "Report mode requires Python 3" >&2; exit 2; }
fi
if [[ $# != 1 || ! -x $1 || -d $1 ]]; then
  echo "Usage: $0 [--report launches | --hardware-gl-report NODE launches | --resize | --palette-layout | --focus-input | --target-hud | --mouse-sensitivity | --live-backup | --save-lifecycle | --pause-report | --pause-buffers | --pause-gpu NODE | --hardware-gl-frame-pacing NODE | --hardware-gl-walk-report NODE | --hardware-gl-edit-report NODE | --input-timing | --hardware-gl-input-timing NODE | --preview-backup FILE] path/to/release/ochre-desktop" >&2
  exit 2
fi
game=$(realpath -- "$1")
for tool in sway swaymsg timeout; do
  command -v "$tool" >/dev/null || { echo "Missing tool: $tool" >&2; exit 2; }
done

work=$(mktemp -d)
compositor=
game_pid=
cleanup() {
  local status=$?
  trap - EXIT
  if [[ -n $game_pid ]]; then
    kill "$game_pid" 2>/dev/null || :
    wait "$game_pid" 2>/dev/null || :
  fi
  if [[ -n $compositor ]]; then
    kill "$compositor" 2>/dev/null || :
    wait "$compositor" 2>/dev/null || :
  fi
  if (( status != 0 )); then
    for log in game compositor input-helper; do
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
if [[ -n $resize || -n $palette ]]; then
  printf '%s\n' 'default_border none' 'default_floating_border none' 'for_window [title="^Ochre Reach [|]"] floating enable' >>"$work/sway.conf"
fi
compositor_env=(WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=1)
game_env=(WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=1)
if [[ -n $render_node ]]; then
  compositor_env+=(WLR_RENDERER=gles2 "WLR_RENDER_DRM_DEVICE=$render_node" LIBGL_ALWAYS_SOFTWARE=0)
  game_env=(WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=0)
else
  compositor_env+=(WLR_RENDERER=pixman)
fi
env "${compositor_env[@]}" sway -c "$work/sway.conf" >"$work/compositor.log" 2>&1 &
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

if [[ -n $focus || -n $input_timing || -n $pause_mode || -n $save_lifecycle ]]; then
  read -ra keyboard_flags <<<"$(pkg-config --cflags --libs wayland-client xkbcommon)"
  cc -std=c11 -Wall -Wextra -Werror "$(dirname -- "$0")/desktop-smoke-keyboard.c" -o "$work/keyboard" "${keyboard_flags[@]}"
  input_mode=focus
  [[ -z $input_timing ]] || input_mode=timing
  [[ -z $render_node ]] || input_mode=hardware-timing
  [[ -z $pause_mode ]] || input_mode=$pause_mode
  [[ -z $save_lifecycle ]] || input_mode=save-lifecycle
  env "${game_env[@]}" OCHRE_DRM_RENDER_NODE="$render_node" OCHRE_TEST_TARGET_HUD="$target_hud" \
    python3 -I "$(dirname -- "$0")/desktop-focus-input.py" "$input_mode" "$game" "${sockets[0]}" "$work"
elif [[ -n $palette ]]; then
  read -ra keyboard_flags <<<"$(pkg-config --cflags --libs wayland-client xkbcommon)"
  cc -std=c11 -Wall -Wextra -Werror "$(dirname -- "$0")/desktop-smoke-keyboard.c" -o "$work/keyboard" "${keyboard_flags[@]}"
  env "${game_env[@]}" "$game" >"$work/game.log" 2>&1 &
  game_pid=$!
  python3 -I "$(dirname -- "$0")/desktop-palette-layout.py" "${sockets[0]}" "$game_pid" "$work"
elif [[ -n $resize ]]; then
  WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=1 "$game" --smoke-resize >"$work/game.log" 2>&1 &
  game_pid=$!
  await_log() {
    for ((i=0; i<150; i++)); do
      grep -Fxq -- "$1" "$work/game.log" && return 0
      kill -0 "$game_pid" 2>/dev/null || break
      sleep 0.05
    done
    grep -Fxq -- "$1" "$work/game.log" && return 0
    echo "Did not observe: $1" >&2
    return 1
  }
  await_log "desktop resize smoke: ready"
  socket=${sockets[0]}
  # Only one exact process in our private compositor may be resized.
  node=$(swaymsg -s "$socket" -t get_tree | jq -er --argjson pid "$game_pid" '
    [.. | objects | select(.pid == $pid and (.name // "" | startswith("Ochre Reach | "))) | .id]
    | if length == 1 then .[0] else error("expected a single test-owned window") end')
  swaymsg -s "$socket" "[con_id=$node] resize set 640 400" | jq -e 'all(.[]; .success)' >/dev/null
  await_log "desktop resize smoke: presented 640x400"
  swaymsg -s "$socket" "[con_id=$node] resize set 1024 640" | jq -e 'all(.[]; .success)' >/dev/null
  await_log "desktop resize smoke: presented 1024x640"
  wait "$game_pid"
  game_pid=
  printf '%s\n' 'desktop resize smoke: presented 640x400 and 1024x640'
else
  args=(--smoke)
  [[ -z $render_node ]] || args=(--smoke-hardware-gl)
  if [[ -n $backup ]]; then
    args+=(--preview-backup "$backup")
  fi
  env "${game_env[@]}" timeout -k 2s 20s "$game" "${args[@]}" >"$work/game.log" 2>&1
  if [[ -n $backup ]]; then
    grep -Fqx 'desktop smoke: loaded read-only backup' "$work/game.log"
  fi
  if ! grep -Fqx 'desktop smoke: presented one frame' "$work/game.log"; then
    echo "Desktop exited without the first-frame confirmation" >&2
    exit 1
  fi
fi
if [[ -z $focus && -z $pause_mode && -z $save_lifecycle && -n $(find "$XDG_DATA_HOME" -mindepth 1 -print -quit) ]]; then
  echo "Smoke unexpectedly wrote to the game data directory" >&2
  exit 1
fi

if [[ -n $report_count ]]; then
  report_args=()
  [[ -z $render_node ]] || report_args=(--hardware-gl)
  env "${game_env[@]}" python3 -I "$(dirname -- "$0")/desktop-launch-report.py" "$game" "$report_count" "${report_args[@]}"
elif [[ -z $resize && -z $palette && -z $focus && -z $input_timing && -z $pause_mode && -z $save_lifecycle ]]; then
  echo "desktop smoke: presented one frame"
fi
