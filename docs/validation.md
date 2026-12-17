# Platform support and release checks

This is a development build. The implementation targets the following environments. The Windows checks below ran locally. Native macOS and Linux builds, signed updates and interactive desktop behavior still need validation before a production cutover.

| Feature | Windows | macOS | Linux X11 | KDE Plasma Wayland |
| --- | --- | --- | --- | --- |
| Accessibility | UI Automation | System Events and AX | AT-SPI over D-Bus | AT-SPI over D-Bus |
| Desktop input | Enigo and Win32 | Enigo and Quartz | libxdo | Remote Desktop portal with libei |
| Window management | Win32 | System Events | xdotool | kdotool |
| Recording | H.264 in MP4 | screencapture and avconvert | X11 and GStreamer | PipeWire portal and GStreamer |
| Settings | Tauri and WebView2 | Tauri and WebKit | Tauri and WebKitGTK | Tauri and WebKitGTK |
| Package targets | x64 MSI and portable ZIP | arm64 app ZIP | x64 AppImage | x64 AppImage |

## Platform setup

Windows requires an unlocked interactive desktop with suitable permissions. An unelevated app may be unable to inspect or control elevated windows. The CLI also looks up applications in the Start catalog.

On macOS allow Accessibility, Automation for System Events and Screen Recording as needed. Check permission for both the calling application and any helper process. System Events uses the foreground app's accessibility tree.

On Linux use a graphical user session with a session bus, Secret Service, AT-SPI and the relevant desktop tools. X11 uses libxdo, xdotool and xset. Install libxdo-dev when building on Debian or Ubuntu. Plasma Wayland requires kdotool, kscreen-doctor, the KDE desktop portal backend, PipeWire and permission for remote desktop and screen sharing. Some display queries need XWayland. For recording install gst-launch-1.0, rawvideoparse, videoconvert, x264enc and mp4mux. On Debian-based systems check the GStreamer tools, base, good, bad and ugly packages. Check `compute desktop permissions` before assuming a compositor supports these operations. A portal permission may only be known after the desktop prompts for it.

## Local checks

- The Windows Rust suite covers command parsing, protocol guards, lease expiry and contention, workflow isolation, queue cancellation, approvals, artifacts, simulated desktop actions, temporary databases, HTTP/MCP servers and a local model stub. A synthetic video test checks MP4 container output without reading the screen.
- The ported Lua fixtures and v2 examples are included in [tests/lua](../tests/lua). Dry runs exercise the Lua layer with simulated responses. They cannot establish native backend parity. The original C++ test suite has no complete one-to-one Rust mapping yet.
- The frontend tests cover settings model validation and search. The TypeScript and production Vite build run independently of Tauri.
- Local package checks read the MSI file table, start Settings in hidden smoke-test mode and exercise the portable CLI in a new configuration directory. The Windows installer is unsigned. A full install and uninstall have not been tested.
- The macOS and Linux backend modules were checked in isolation on Windows with platform calls stubbed where necessary. The native dependency graph, system permissions, desktop interaction and packaging need their own OS runners.

## Checks before release

1. Run the [CI matrix](../.github/workflows/ci.yml) with a clean lockfile install on each target.
2. Check native app launch, focus, window movement, snapshots, clipboard and input using a disposable editor. Verify that a lost focus guard stops delivery. Test DPI scaling, clipping, a second screen, locked sessions and revoked permissions. Capture currently targets the primary monitor.
3. Record a short command in an empty desktop session, inspect playback and duration, cancel a second command and check retention. Verify portal consent on Plasma and rejection behavior on another compositor.
4. Review Settings in light, dark and system themes, with keyboard-only navigation and a screen reader. Test failed saves, unsaved changes, login registration, credential storage and tray start, stop and restart. Browser and webview interaction was excluded from the local verification run.
5. Run representative provider calls with approved test credentials. Exercise managed browser inspection and native navigation separately in a test profile with explicit permission. Browser inspection and real provider requests remain unverified.
6. Smoke test installation and removal using clean machines. Verify the CLI and desktop app stay together after updating, and an invalid signature prevents installation. A portable copy should be updated by replacing the extracted folder.

## Release staging

Run `./scripts/package.ps1` in PowerShell 7. A manual workflow dispatch stages native packages. The signed option requires the repository variable `COMPUTE_UPDATE_PUBLIC_KEY` and secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. For Developer ID signing and notarization supply `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID`. The workflow imports a PKCS #12 certificate into the macOS runner. Windows Authenticode signing is separate from updater signatures.

Update the workspace version in Cargo.toml and refresh Cargo.lock. Tauri and the manifest script read the workspace version. Unsigned local packages go under `dist/vVERSION/`. The manifest job assembles `latest.json` from the signed artifacts for `vVERSION`. Inspect signatures, versions, names and the resulting URLs before publishing any release. The workflow has read-only repository permissions and never publishes. Development builds without a public key disable update installation.
