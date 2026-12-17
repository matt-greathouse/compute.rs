# Changelog

## 0.2.0 (unreleased)

This release introduces protocol v2. See [migration](docs/migration.md) before switching.

- Group terminal and Lua commands by task. Discover input schemas with `compute --json schema`.
- Define Lua workflows with a declarative commands table. Built-in modules remain embedded.
- Move HTTP routes to /v2 and keep /mcp for registered apps.
- Start with an isolated data directory and credential namespace. Prior data stays in place.
- Run native desktop actions on one executor while handling session management and inference independently.
- Preserve escaped Unicode, JSON nulls and empty arrays. Reject conflicting argument forms.
- Detect failed startup, lost leases and abandoned operations. Confirm server readiness before reporting success.
- Search settings by control, undo immediate preferences and see service status across pages.

## 0.1.0

Initial Rust implementation with CLI, daemon, Lua workers, HTTP and MCP, native desktop backends and Tauri settings.
