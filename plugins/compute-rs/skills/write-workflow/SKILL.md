---
name: write-workflow
description: Use when someone wants to write, review, test or package a typed Lua workflow for compute.rs 0.3, including converting an existing script into an app.
---

# Write a Compute workflow

Use the connected tools for installed workflows when requested. A newly
written Lua file needs local review and installation before it appears as a
tool. Distinguish expected results from verified runs.

## Start with a runnable command

For a first example, use [main.lua](examples/labels/main.lua) and
[app.toml](examples/labels/app.toml). Give the user the files or their complete
contents in a folder named `labels`. The example formats text in memory.
It needs no model, browser, desktop input or HTTP server.

With an access level saved in Settings → Permissions, run from the parent
directory. Use `.\compute.exe` in PowerShell if the executable is in the
current directory and absent from PATH.

```sh
compute --json workflow schema labels/main.lua
compute --json workflow run labels/main.lua generate --prefix Box --count 3
```

The result's `text` should contain three lines, from `Box 1` to `Box 3`.
Try `--count 0` to check that input validation rejects it.

## Adapt the example

1. Identify the desired result, inputs and any external effects. Keep top-level
   code declarative. Schema discovery executes top-level Lua. Review unfamiliar
   code before suggesting any command that loads it. Even a dry run can perform
   file or process operations in Full Access.
2. Return `compute.app` with a name, title, version and commands. Give each command
   a unique name using letters, digits, underscores or hyphens. Avoid the
   reserved `compute_` prefix. Declare the description, typed input, optional
   output and `run(ctx, input)`. Return a table matching the output.
3. Use `compute.string()`, `compute.integer()`, `compute.number()` or
   `compute.boolean()` for required inputs. Use explicit field definitions
   such as `{ type = "integer", minimum = 1, maximum = 10, default = 1 }`
   for optional inputs with defaults. Bound loops and check `ctx:cancelled()`
   during long work. Use `ctx:progress({ step = "formatting" })` for milestones.
4. For desktop work, request the relevant redacted schema if the exact API is
   unknown. Use Compute's native input APIs. Inspect the target, verify focus,
   act, then poll for the expected state. Group related actions in one session.
   Use page JavaScript only to read state and measure targets. Never inject
   clicks, events, keystrokes or form values. Recheck focus after any approval.
5. Supply a valid test and a boundary case, each with the expected outcome.
   Explain any permissions or persistent changes before the user runs it.

## Install only when requested

Keep `app.toml` alongside `main.lua`. Use a unique app ID, which becomes
the MCP namespace. For the example, run these commands after reviewing the files.

```sh
compute apps install labels/app.toml
compute apps info labels
compute --json workflow run labels generate --prefix Box --count 3
```

Installation copies a trusted package into the profile and refuses to overwrite
an existing package. For an app still under development, Apps → Add Lua app
can link the manifest instead. A connected MCP client can discover
`labels.generate` after refreshing its tools. The HTTP server can stay off for CLI use.
