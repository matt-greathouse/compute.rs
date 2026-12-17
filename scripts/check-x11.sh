#!/usr/bin/env bash
# Start Xvfb before D-Bus so activated desktop services inherit DISPLAY and XAUTHORITY.
set -euo pipefail
[[ "${GITHUB_ACTIONS:-}" == true && -n "${DISPLAY:-}" && -z "${WAYLAND_DISPLAY:-}" ]] || exit 2
[[ "${XAUTHORITY:-}" == */xvfb-run.*/Xauthority ]] || exit 2
COMPUTE_HOME="$(mktemp -d)"
export COMPUTE_HOME
printf "access='full'\n" > "$COMPUTE_HOME/config.toml"
export COMPUTE_LOG=off GTK_A11Y=atspi GDK_BACKEND=x11 XDG_SESSION_TYPE=x11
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
  "$cli" --json screen snapshot --max-nodes 120 > "$COMPUTE_HOME/snapshot.json" &&
    jq -e '.data.refs | any(.source == "atspi" and .accepts_text_input)' "$COMPUTE_HOME/snapshot.json" >/dev/null
}
openbox &
wm=$!
wait_for window_manager_ready
# Keep an X client connected while selecting the primary output and capturing.
xrandr --output screen --primary
xrandr --listactivemonitors
zenity --entry --title="Compute test" --text="Enter the test phrase" > "$COMPUTE_HOME/entry.txt" &
dialog=$!
# Keep daemon diagnostics in the job log if a native operation fails.
"$cli" daemon run &
daemon_ready() { "$cli" --no-start daemon status >/dev/null 2>&1; }
wait_for daemon_ready
wait_for entry_ready
"$cli" --json screen capture --max-dimension 600 |
  tee "$COMPUTE_HOME/screenshot.json"
jq -e '.ok and .data.width == 600' "$COMPUTE_HOME/screenshot.json"
"$cli" --json keyboard type --focus-pid "$dialog" --text "compute"
"$cli" --json keyboard press --focus-pid "$dialog" --keys Enter
wait "$dialog"
dialog=""
grep -qx compute "$COMPUTE_HOME/entry.txt"

# Test recording in the virtual display after the editor closes.
printf 'recording = true\n' >> "$COMPUTE_HOME/config.toml"
"$cli" --json workflow run tests/lua/app-basic.lua slow --delay 2 |
  tee "$COMPUTE_HOME/result.json"
recording=$(jq -er '.recording.path' "$COMPUTE_HOME/result.json")
test -s "$recording"
ffprobe -v error -select_streams v:0 -show_entries stream=codec_name -of csv=p=0 "$recording" | grep -qx h264
