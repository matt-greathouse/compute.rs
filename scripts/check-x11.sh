#!/usr/bin/env bash
# Run with dbus-run-session and xvfb-run on the disposable Linux CI runner only.
set -euo pipefail
[[ "${GITHUB_ACTIONS:-}" == true && -n "${DISPLAY:-}" && -z "${WAYLAND_DISPLAY:-}" ]] || exit 2
[[ "${XAUTHORITY:-}" == */xvfb-run.*/Xauthority ]] || exit 2
COMPUTE_HOME="$(mktemp -d)"
export COMPUTE_HOME
export COMPUTE_LOG=off GTK_A11Y=atspi GDK_BACKEND=x11
cli="$PWD/target/debug/compute"
wm=""
dialog=""
cleanup() {
  "$cli" --no-start daemon stop >/dev/null 2>&1 || true
  if [[ -n "$dialog" ]]; then kill "$dialog" 2>/dev/null || true; fi
  if [[ -n "$wm" ]]; then kill "$wm" 2>/dev/null || true; fi
}
trap cleanup EXIT
wait_for() {
  local deadline=$((SECONDS+20))
  until "$@"; do
    if (( SECONDS >= deadline )); then
      echo "Timed out waiting for $1" >&2
      return 1
    fi
    sleep 0.2
  done
}
window_manager_ready() { xprop -root _NET_SUPPORTING_WM_CHECK | grep -q "window id"; }
entry_ready() {
  "$cli" --json desktop snapshot --max-nodes 120 > "$COMPUTE_HOME/snapshot.json" &&
    jq -e '.data.refs | any(.source == "atspi" and .acceptsTextInput)' "$COMPUTE_HOME/snapshot.json" >/dev/null
}
xrandr --output screen --primary
openbox &
wm=$!
wait_for window_manager_ready
zenity --entry --title="Compute test" --text="Enter the test phrase" > "$COMPUTE_HOME/entry.txt" &
dialog=$!
wait_for entry_ready
"$cli" --json desktop screenshot --max-dimension 600 | jq -e '.data.width == 600'
"$cli" --json input type --focus-pid "$dialog" --text "compute"
"$cli" --json input press --focus-pid "$dialog" --keys Enter
wait "$dialog"
dialog=""
grep -qx compute "$COMPUTE_HOME/entry.txt"

# Test recording in the virtual display after the editor closes.
printf 'recording = true\n' > "$COMPUTE_HOME/config.toml"
result=$("$cli" --json app run tests/lua/app-basic.lua slow --delay 2)
recording=$(jq -er '.recording.path' <<< "$result")
test -s "$recording"
ffprobe -v error -select_streams v:0 -show_entries stream=codec_name -of csv=p=0 "$recording" | grep -qx h264
