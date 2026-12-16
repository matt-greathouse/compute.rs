# Moving from computer.cpp to Compute

Compute starts with a new configuration and empty history. The Rust binaries run independently of the original installation. Keep the original files and any logs or recordings you need until your workflows pass on the new installation.

## Move one workflow first

1. Quit the old tray app and stop its daemon and servers. Avoid having both tools control a desktop at once.
2. Put both Compute executables in the same directory. Run `compute doctor` and `compute config path`. Set `COMPUTE_HOME` to an absolute path before starting any processes if you want an isolated trial directory. The OS credential store is shared across Compute directories.
3. Choose General preferences in Settings. Appearance and login preferences apply immediately. Recreate model providers and profiles, then test and save. Enter keys again. For unattended use set `COMPUTE_KEY_LOCAL` for a provider named `local`, or replace LOCAL with the uppercase provider name with hyphens converted to underscores.
4. Review each app file, update it using the table below and run `compute --json app schema ./example.lua`. Start with non-destructive commands. A dry run still evaluates Lua, including file access and external programs.
5. Use Server & Apps to register trusted apps with absolute paths. Review the built-in desktop app and remove its registration if the server should have no desktop tools. Configure the server token, listener and allowed origins, save, then restart the server.
6. Update clients with the new routes and names in [Automation](automation.md). Refresh the MCP tool list. Re-grant OS permissions to the executables that will run the automation. Use a fresh managed browser profile. Previous sessions, references, operations, keys, screenshots and recordings are never imported.

## Command changes

| Previous invocation | New invocation |
| --- | --- |
| `computer.cpp app run FILE CMD --message hi --async` | `compute app run FILE CMD --async --message hi` |
| `computer.cpp app operation get FILE ID` | `compute operation get ID` |
| `computer.cpp app operation approve FILE ID APPROVAL` | `compute operation approve ID --approval-id APPROVAL` |
| `computer.cpp app serve --configured` | `compute serve` |
| `computer.cpp app serve FILE` | `compute serve FILE` with the HTTP and MCP alias `app` |
| `computer.cpp session run -- PROGRAM` | `compute exec -- PROGRAM` |
| `computer.cpp state` | `compute desktop state` |
| `computer.cpp snapshot --interactive --with-bounds` | `compute desktop snapshot --interactive-only` |
| `computer.cpp screenshot PATH --max-dim 1200` | `compute desktop screenshot --path ABSOLUTE_PATH --max-dimension 1200` |
| `computer.cpp click @e1` | `compute input click --target @e1` |
| `computer.cpp press Cmd+L` | `compute input press --keys Cmd+L` |
| `computer.cpp image info PATH` | `compute image info --path ABSOLUTE_PATH` |

Place global flags before the command and app execution flags before command-specific arguments. Use `--input` with a JSON object for nested values. Use `--json` to get a result object with `ok` and either `data` or an error code and message. Recreate any client parsing legacy output.

## Lua changes

| Old | New |
| --- | --- |
| `local ac = require("computer_cpp")` | `local ac = require("compute")` |
| `ac.app.define({...})` | `ac.app {...}` |
| `handler = function(ctx, args)` in an app command | `run = function(ctx, args)` |
| `{type="string", required=true}` | `ac.string()` or the explicit schema |
| Bundled command `computer_status` | `status` on the `desktop` app |

See [the greeting example](../examples/hello.lua). Every app invocation uses its own Lua VM in a worker process. Persist any required cross-command data explicitly. Files that depend on the old Lua interpreter, global environment or native modules need individual review.

## Rollback

Stop the new HTTP service, quit its tray app and run `compute daemon stop`. Restore the original client commands and launch the previous installation. Keep the two data directories separate. There is no conversion step to undo.
