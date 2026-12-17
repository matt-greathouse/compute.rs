# Automation reference

## Author a command

[examples/hello.lua](../examples/hello.lua) exports a typed Lua app. Return the app object at the end of the file. A command declares a description, input, optional output and a `run(ctx, input)` function. Use `compute.string()`, `integer()`, `number()`, `boolean()`, `array()` or `object()` on the module. Helpers default to required. Explicit field schemas support defaults, descriptions and constraints.

```lua
local compute = require("compute")
return compute.app {
  name = "count", title = "Counter", version = "2.0.0",
  commands = {
    ["repeat-text"] = {
      description = "Repeat a short phrase.",
      input = {
        phrase = compute.string(),
        count = compute.integer { minimum = 1, maximum = 5 },
      },
      output = { text = compute.string() },
      run = function(ctx, input)
        ctx:progress { step = "formatting" }
        return { text = string.rep(input.phrase, input.count, " ") }
      end,
    },
  },
}
```

Save as `count.lua`. Run `compute workflow run count.lua repeat-text --phrase hi --count 2`. Use `compute run file.lua --var name=value -- arg1 arg2` for plain scripts. Use `--dry-run` to inspect simulated actions and `--timeout` for a deadline in seconds. A worker is a separate process with the invoking user's privileges. Treat every script as trusted code.

Long-running commands can call `ctx:progress`, `ctx:cancelled()`, `ctx:trace`, `ctx:artifact_bytes` and `ctx:request_approval`. See the [approval](../tests/lua/app-approval.lua) and [artifact](../tests/lua/app-artifact.lua) examples in the source tree. An approval can release the desktop while the user decides. Recheck application focus and the target before acting on approval.

```sh
compute --json workflow run examples/hello.lua greet --async --name Ada
compute operation get ID
compute operation result ID --wait 30
compute operation cancel ID
compute operation approve ID --approval-id APPROVAL --note "Reviewed"
compute operation deny ID --approval-id APPROVAL --note "Stop here"
```

Use the UUID returned when starting a job. Read the pending approval ID from the operation. Poll until the status changes from `running` to `completed`, `failed` or `cancelled`. Results, progress, traces and artifacts live in the per-user `operations/ID` directory. Cancellation stops the worker. External programs it has already launched can continue running.

## Control the desktop

Native pointer movement follows a curved path that ends at the requested coordinates. Travel time varies with distance. Click pauses, scrolling, key holds and typing intervals vary by default. Use `humanize=false` or `jitter=0` for predictable input. The default `jitter` is 0.22 and the maximum is 0.6. Set `instant=true` to skip pointer travel, or supply `duration_ms` for a fixed travel duration. Focus and permission checks can take additional time.

Lua `compute.type(text)` and the desktop `type_text` tool type one character at a time. Set `hold_ms` to fix the delay between characters or the hold time for a key chord. With Full Access, `paste=true` explicitly uses the clipboard and replaces its contents.

The daemon starts automatically for desktop commands. Check `compute capabilities`, `compute desktop permissions` and `compute desktop status` before input. A typical sequence uses `compute screen snapshot`, `compute target find --query Save` and `compute target resolve --target @e1`. Choose the actual reference from the newest snapshot. Use a focus guard such as `--focus-app NAME` for actions. A reference refers to captured geometry and may become stale after a layout change.

Use `compute --session demo exec -- PROGRAM` to give a child program a single desktop lease. It inherits `COMPUTE_SESSION` and `COMPUTE_TOKEN`. Keep the token private. Separate CLI calls acquire and release short-lived access automatically. For explicit control use `compute --json session acquire --owner example --ttl-ms 60000` and pass the returned token in the environment for renew and release. Inspect status, events and metrics with `compute session status`, `events` and `metrics`. Use `compute metrics` for Prometheus text output.

`compute schema` lists [protocol methods and parameter schemas](protocol.md). `compute call METHOD --params JSON` sends a JSON object. `compute batch` reads an ordered array of steps from stdin, returning one response per executed step. Add `--keep-going` to continue after errors. For example, this batch reads status without sending input.

```json
[{"method":"ping"},{"id":"desktop","method":"desktop.status"}]
```

Use [structured browser inspection](browser.md) for page information and target rectangles. Input goes through the native keyboard and pointer APIs. Give file arguments to the daemon as absolute paths because the daemon may have started in a different working directory.

## HTTP and MCP

Register `examples/hello.lua` as `app` in Settings → Apps. Run `compute server start` to serve all available integrations. See [Apps and access](apps.md). The default listener is `127.0.0.1:8787`. For authenticated connections, set a server token and send `Authorization: Bearer TOKEN`. A non-loopback listener requires a token. Protect all network access with TLS through a trusted proxy. An allowed caller can invoke registered commands and access operation data. Every client shares the current access policy.

| Method | Route | Purpose |
| --- | --- | --- |
| GET | `/v2/health` | Readiness and aliases |
| GET | `/v2/apps` | All schemas |
| GET | `/v2/apps/app` | Command schema for alias app |
| POST | `/v2/apps/app/greet` | Send `{"name":"Ada"}` as application/json. Add `?async=true` to return an ID |
| GET | `/v2/operations/ID` | Progress and approval requests |
| GET | `/v2/operations/ID/result` | Status or final result |
| POST | `/v2/operations/ID/cancel` | Request cancellation |
| POST | `/v2/operations/ID/approve` or `/deny` on the same operation | Send `{"approval_id":"...","note":"Reviewed"}` |
| POST | `/mcp` | Stateless JSON-RPC |

MCP supports initialize, ping, tools/list and tools/call over JSON POST. Choose `app.greet` for the example. Set `_async` in the tool arguments to start a job and use `operation.get` and `operation.result` with its ID. The bundled app has the alias `desktop` when enabled. Use `compute workflow schema desktop` for its exact tools and coordinate formats.

## Models and storage

Models are optional for assistant connections. For workflows that call a model, edit the file shown by `compute config path`. Update the existing values in place. Keep top-level settings before tables. This example shows the relevant fields only.

```toml
active = "main"
browser_profile = "default"
proxy = ""
origins = []

[providers.local]
endpoint = "http://127.0.0.1:8000/v1"
authenticated = false

[profiles.main]
provider = "local"
model = "local-model"
temperature = 0.7
timeout = 120
```

When authentication is enabled, supply `COMPUTE_KEY_LOCAL` for this provider or keep its existing stored key. Never put credentials in TOML. Review the provider URL before reusing credentials. Model calls and CLI profile tests require Full Access.

The configured provider endpoint is an OpenAI-compatible API base such as `http://127.0.0.1:8000/v1`. The client appends `/chat/completions`. For remote endpoints use HTTPS. Test a saved profile with `compute model test --profile main`. Environment overrides take precedence over saved credentials. Use Settings → General to enable per-command recording and choose retention. Expired recordings are cleaned up at the next recording. This policy excludes traces, captures and artifacts. Review and remove sensitive data separately.
