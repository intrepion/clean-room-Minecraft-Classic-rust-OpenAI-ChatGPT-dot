#!/usr/bin/env bash
# The workflow runs this only in a fresh GitHub-hosted Linux runner.
set -euo pipefail
if [[ ${GITHUB_ACTIONS:-} != true || ${RUNNER_ENVIRONMENT:-} != github-hosted || $# != 1 ]]; then
  echo 'Run this check in the disposable GitHub-hosted Android job.' >&2
  exit 2
fi
apk="$(realpath -- "$1")"
[[ -f $apk ]]
cd -- "$(dirname -- "$0")/.."
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:?Android SDK is required}}"
readonly image='system-images;android-35;google_apis_ps16k;x86_64'
readonly serial='emulator-5556'
readonly component='com.intrepion.ochrereach/.MainActivity'
work="$(mktemp -d)"
emu_pid=
cleanup() {
  status=$?
  if [[ -n $emu_pid ]]; then
    timeout 10 "$sdk/platform-tools/adb" -s "$serial" emu kill >/dev/null 2>&1 || true
    if kill -0 "$emu_pid" 2>/dev/null; then kill "$emu_pid" 2>/dev/null || true; fi
    wait "$emu_pid" 2>/dev/null || true
  fi
  if (( status != 0 )) && [[ -f "$work/emulator.log" ]]; then tail -60 "$work/emulator.log" >&2; fi
  rm -rf -- "$work"
}
trap cleanup EXIT
export ANDROID_USER_HOME="$work/user" ANDROID_AVD_HOME="$work/avd"
mkdir -p "$ANDROID_USER_HOME" "$ANDROID_AVD_HOME" "$work/sdk"
export ANDROID_HOME="$work/sdk" ANDROID_SDK_ROOT="$work/sdk"
cp -R -- "$sdk/licenses" "$ANDROID_SDK_ROOT/licenses"
for tool in platform-tools cmdline-tools; do
  # Do not allow package updates to follow a link into the base SDK.
  mkdir -p "$ANDROID_SDK_ROOT/$tool"
  cp -a -- "$sdk/$tool/." "$ANDROID_SDK_ROOT/$tool/"
done
sdkmanager="$ANDROID_SDK_ROOT/cmdline-tools/latest/bin/sdkmanager"
avdmanager="$ANDROID_SDK_ROOT/cmdline-tools/latest/bin/avdmanager"
echo 'Installing the official emulator and the 16 KiB image into the disposable SDK.'
timeout 300 "$sdkmanager" --sdk_root="$ANDROID_SDK_ROOT" --channel=0 emulator "$image"
[[ -x "$ANDROID_SDK_ROOT/emulator/emulator" ]]
printf 'no\n' | "$avdmanager" create avd --name ochre-16k --package "$image" --abi x86_64
emulator=("$ANDROID_SDK_ROOT/emulator/emulator" -avd ochre-16k -port 5556 -no-window
  -no-snapshot -no-audio -no-boot-anim -gpu swiftshader_indirect -memory 2048)
if [[ ! -r /dev/kvm || ! -w /dev/kvm ]]; then
  # Select the existing KVM group for this subprocess on the disposable runner.
  # Do not chmod devices, install packages, or edit host configuration.
  [[ -c /dev/kvm ]] || { echo 'Hosted runner has no KVM device.' >&2; exit 1; }
  emulator=(sudo -n -u "$(id -un)" -g "$(stat -c %G /dev/kvm)" --
    env HOME="$HOME" ANDROID_HOME="$ANDROID_HOME" ANDROID_SDK_ROOT="$ANDROID_SDK_ROOT"
    ANDROID_USER_HOME="$ANDROID_USER_HOME" ANDROID_AVD_HOME="$ANDROID_AVD_HOME" "${emulator[@]}")
fi
adb=("$sdk/platform-tools/adb" -s "$serial")
if "${adb[@]}" get-state >/dev/null 2>&1; then
  echo "Refusing to use an existing emulator on $serial." >&2
  exit 1
fi
"${emulator[@]}" >"$work/emulator.log" 2>&1 &
emu_pid=$!
booted=
deadline=$((SECONDS + 230))
while (( SECONDS < deadline )); do
  kill -0 "$emu_pid" 2>/dev/null || { echo 'Emulator stopped before boot.' >&2; exit 1; }
  complete="$(timeout 4 "${adb[@]}" shell getprop sys.boot_completed 2>/dev/null || true)"
  if [[ ${complete//$'\r'/} == 1 ]]; then booted=yes; break; fi
  sleep 2
done
[[ $booted == yes ]] || { echo 'Emulator did not finish booting.' >&2; exit 1; }
pages="$(timeout 15 "${adb[@]}" shell getconf PAGE_SIZE)"
[[ ${pages//$'\r'/} == 16384 ]] || { echo "Unexpected Android page size: $pages" >&2; exit 1; }
printf 'Android runtime page size: 16384 bytes\n'
timeout 60 "${adb[@]}" install "$apk"
timeout 15 "${adb[@]}" shell input keyevent KEYCODE_WAKEUP
timeout 15 "${adb[@]}" shell wm dismiss-keyguard
timeout 30 "${adb[@]}" shell am start -W -n "$component" | tee "$work/launch.log"
grep -q '^Status: ok' "$work/launch.log"
for (( attempt=0; attempt<5; attempt++ )); do
  if timeout 12 "${adb[@]}" shell uiautomator dump /data/local/tmp/ochre-window.xml >/dev/null &&
     timeout 8 "${adb[@]}" exec-out cat /data/local/tmp/ochre-window.xml >"$work/window.xml" &&
     python3 scripts/verify-android-launch.py "$work/window.xml"; then
    exit 0
  fi
  sleep 1
done
exit 1
