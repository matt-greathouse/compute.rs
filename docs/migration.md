# Upgrading to Compute 0.3

## Settings changes in 0.3

Existing 0.3 settings and keys remain usable. General includes recording and update preferences. Apps includes browser selection and integration controls. Permissions manages allowlists. Connections replaces Server and includes troubleshooting. Models and providers, browser profile names, proxies and allowed origins remain in [TOML](automation.md#models-and-storage).

Use `compute config path` to locate the file. Settings automatically picks up external edits. If an edit conflicts with your draft, copy any changes you want to keep before choosing Reload. Reapply them after reloading.

## From 0.2

1. Stop the old server and daemon, then quit Settings. Keep the existing v2 data directory, providers, credentials and profiles.
2. Open the new Settings → Permissions. Choose Limited Access or Full Access and save. An absent choice blocks automation and server startup.
3. Review Apps. The previous built-in desktop entry becomes automatic. Existing custom aliases that collide with built-ins move to `local_NAME`, with a numeric suffix when needed. Review detected executable locations and disable unwanted tools.
4. Replace `compute server start FILE` with a trusted registration in Apps and `compute server start`. The existing /mcp and /v2 routes remain. Check `compute apps list` and refresh the MCP client's tools. See [Apps and access](apps.md) for permissions and package registration.

## From computer.cpp or 0.1

### Start fresh

1. Stop existing workflows and HTTP services. Use the old executable to run `compute daemon stop` and quit the old tray application. Keep its files if you may need to roll back.
2. Unset any old COMPUTE_HOME override, or choose a **new empty directory**. An explicit override is used as-is. Otherwise the new directory is the previous default Compute configuration root with a v2 subdirectory. Run `compute config path` to see the exact location.
3. Review inherited environment variables. COMPUTE_KEY_LOCAL and COMPUTE_SERVER_TOKEN still override the keyring. Clear stale COMPUTE_SESSION and COMPUTE_TOKEN values. Stored credentials now use the compute.rs.v2 service and are shared across v2 homes.
4. Run `compute config init` once or open Settings. Recreate trusted app registrations in Apps. For workflows that use models, restore provider and profile tables in TOML and supply credentials via environment variables. The desktop app registration starts enabled. Choose an access level before starting the server.
5. Run `compute doctor` and check native permissions. Set up recording, browser profiles and startup preferences again as needed. Point HTTP clients at /v2 and refresh MCP tool discovery.

There is no automatic conversion of settings, secrets, history, browser data, recordings or artifacts. To roll back, quit the new service and daemon and return to the previous executable, environment and configuration. Never run two versions against the same desktop concurrently.

## CLI conversion

| Earlier usage | 0.2 |
| --- | --- |
| computer.cpp state | compute desktop state |
| computer.cpp snapshot --interactive --with-bounds | compute screen snapshot --interactive-only |
| computer.cpp screenshot PATH --max-dim 1200 | compute screen capture --path PATH --max-dimension 1200 |
| computer.cpp click @e1 | compute mouse click --target @e1 |
| computer.cpp press Cmd+L | compute keyboard press --keys Cmd+L |
| computer.cpp app run FILE CMD --message hi --async | compute workflow run FILE CMD --async --message hi |
| computer.cpp app operation get FILE ID | compute operation get ID |
| computer.cpp app operation approve FILE ID APPROVAL | compute operation approve ID --approval-id APPROVAL |
| computer.cpp session run -- PROGRAM | compute exec -- PROGRAM |
| compute app schema / run | compute workflow schema / run |
| compute app launch NAME | compute app launch --name NAME |
| compute app activate-pid PID | compute app activate --pid PID |
| compute desktop screenshot / snapshot | compute screen capture / snapshot |
| compute desktop session-state | compute desktop status |
| compute input click / move / drag / down / up / scroll | compute mouse click / move / drag / down / up / scroll |
| compute input press / type | compute keyboard press / type |
| compute browser eval | [compute browser inspect --op page](browser.md) |
| compute config test | compute model test |
| compute serve [FILE] or computer.cpp app serve [FILE] | register FILE in Apps, then compute server start |

Place global flags before the command. Place workflow flags before app-specific fields. Use kebab-case flags such as `--focus-pid` and snake_case in JSON. Choose either `--params` or named options. Workflow commands use `--input` for nested JSON. Commands without changed names retain their groups. See [the complete method mapping](protocol.md).

## Lua and network clients

Use `local c = require("compute")`. Replace `computer_cpp`, `app.define` and incremental `app:command` registration with a single returned `c.app` definition. Put each command in its commands table and use a run function. See [the working example](../examples/hello.lua). Move direct input calls to `c.mouse.click {target="@e1"}`, `c.keyboard.press {keys="Ctrl+S"}` and `c.keyboard.type {text="Hello"}`. Use `c.screen.capture {path=path}` for screenshots. Explicit JSON nulls use `c.json.null`. Use `c.json.array()` for an empty array.

Replace /v1/apps/NAME/schema with /v2/apps/NAME and /v1/apps/NAME/commands/CMD with /v2/apps/NAME/CMD. Other REST paths change from /v1 to /v2. Errors now contain error.code, error.message and error.details. Use approval_id in operation payloads. MCP retains its standard JSON-RPC field names and /mcp endpoint.
