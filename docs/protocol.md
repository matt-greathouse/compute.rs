# Compute protocol v2

Run `compute --json schema` to read the version, supported method names and JSON Schemas under `data.schemas`. Parameter schemas describe the accepted fields for a command family. Individual actions also check required inputs, focus and desktop access when they run. Use `compute --json workflow schema desktop` for the separate catalog of published workflow commands.

## Naming

Use a space in CLI commands, a dot in method identifiers and snake_case for parameter keys. For example, `compute desktop wait --delay-ms 20` corresponds to `c.desktop.wait { delay_ms = 20 }` after `local c = require("compute")`. Use `compute call desktop.wait --params '{"delay_ms":20}'` for JSON input. Do not mix JSON parameters with named flags. In PowerShell, quote references such as `'@e1'`.

The CLI and worker send one line of JSON per request to the local daemon. A minimal request looks like this.

```json
{"version":2,"session":"default","method":"ping","params":{}}
```

Requests may include a lease `token`, `operation_id` and absolute Unix `deadline_ms`. Clients should use the CLI or Lua worker to manage desktop leases. Keep tokens out of logs. A successful response has `ok: true` and a `data` field. Failed requests use a structured error.

```json
{"ok":false,"error":{"code":"invalid_input","message":"expected an object","details":{}}}
```

Handle errors by code. For example, refresh desktop ownership for `invalid_lease` and stop on `operation_cancelled`. Batch steps carry individual results. Check each step even when the batch itself succeeded. For HTTP, MCP, approvals and background jobs see [automation](automation.md).

The new `integration.invoke` method maps to `compute integration invoke` and accepts `app`, `action` and action-specific `query`, `url` or `target_id`. Prefer named commands in [the app catalog](apps.md). A `permission_denied` response means the current grants or target verification do not allow this operation.

## Method migration

| Earlier daemon method | Protocol v2 | CLI |
| --- | --- | --- |
| `ping` | `ping` | `compute ping` |
| `capabilities` | `capabilities` | `compute capabilities` |
| `schema` | `schema` | `compute schema` |
| `shutdown` | `daemon.stop` | `compute daemon stop` |
| `batch` | `batch` | `compute batch` |
| `control_session_acquire` | `session.acquire` | `compute session acquire` |
| `control_session_resume` | `session.resume` | `compute session resume` |
| `control_session_renew` | `session.renew` | `compute session renew` |
| `control_session_release` | `session.release` | `compute session release` |
| `control_session_status` | `session.status` | `compute session status` |
| `control_session_metrics` | `session.metrics` | `compute session metrics` |
| `control_session_events` | `session.events` | `compute session events` |
| `desktop_session_state` | `desktop.status` | `compute desktop status` |
| `desktop_wake` | `desktop.wake` | `compute desktop wake` |
| `state` | `desktop.state` | `compute desktop state` |
| `permissions` | `desktop.permissions` | `compute desktop permissions` |
| `open_permissions` | `desktop.open_permissions` | `compute desktop open-permissions` |
| `app_active` | `app.active` | `compute app active` |
| `app_launch` | `app.launch` | `compute app launch` |
| `app_activate_pid` | `app.activate` | `compute app activate` |
| `window_active` | `window.active` | `compute window active` |
| `window_list` | `window.list` | `compute window list` |
| `window_activate` | `window.activate` | `compute window activate` |
| `window_close` | `window.close` | `compute window close` |
| `window_bounds` | `window.bounds` | `compute window bounds` |
| `snapshot` | `screen.snapshot` | `compute screen snapshot` |
| `screenshot` | `screen.capture` | `compute screen capture` |
| `observe_events` | `observe.events` | `compute observe events` |
| `observe_frames` | `observe.frames` | `compute observe frames` |
| `get` | `target.get` | `compute target get` |
| `target_find` | `target.find` | `compute target find` |
| `target_resolve` | `target.resolve` | `compute target resolve` |
| `target_explain` | `target.explain` | `compute target explain` |
| `click` | `mouse.click` | `compute mouse click` |
| `mouse_down` | `mouse.down` | `compute mouse down` |
| `mouse_up` | `mouse.up` | `compute mouse up` |
| `mouse_move` | `mouse.move` | `compute mouse move` |
| `mouse_drag` | `mouse.drag` | `compute mouse drag` |
| `scroll` | `mouse.scroll` | `compute mouse scroll` |
| `press` | `keyboard.press` | `compute keyboard press` |
| `type` | `keyboard.type` | `compute keyboard type` |
| `clipboard_read` | `clipboard.read` | `compute clipboard read` |
| `clipboard_write` | `clipboard.write` | `compute clipboard write` |
| `clipboard_paste` | `clipboard.paste` | `compute clipboard paste` |
| `image_info` | `image.info` | `compute image info` |
| `image_split` | `image.split` | `compute image split` |
| `open_url` | `browser.open` | `compute browser open` |
| `browser_eval` | `browser.inspect` | [compute browser inspect --op page](browser.md) |
| `wait` | `desktop.wait` | `compute desktop wait` |
| `llm_chat` | `model.chat` | `compute model chat` |

## Common field conversions

| Earlier JSON | Current JSON or Lua | CLI flag |
| --- | --- | --- |
| `focusPid` | `focus_pid` | `--focus-pid` |
| `focusApp` | `focus_app` | `--focus-app` |
| `maxNodes` | `max_nodes` | `--max-nodes` |
| `interactiveOnly` | `interactive_only` | `--interactive-only` |
| `maxDimension` | `max_dimension` | `--max-dimension` |
| `frontmostWindowOnly` | `frontmost_window_only` | `--frontmost-window-only` |
| `clickCount` | `click_count` | `--click-count` |
| `holdMs` | `hold_ms` | `--hold-ms` |
| `durationMs` | `duration_ms` | `--duration-ms` |
| `ttlMs` | `ttl_ms` | `--ttl-ms` |
| `delayMs` | `delay_ms` | `--delay-ms` |
| `timeoutMs` | `timeout_ms` | `--timeout-ms` |
| `approvalId` | `approval_id` | `--approval-id` |

Keep the names required by external protocols such as MCP and provider APIs. User-defined workflow fields follow each workflow's published schema.
