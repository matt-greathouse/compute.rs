# Architecture

Compute ships three executables. The browser starts a dedicated Native Messaging host for each connected extension. The settings and tray application starts a sibling CLI process to serve registered apps. The CLI also runs as a daemon, supervisor or Lua worker. These roles keep native input serialized and give each script a fresh Lua VM.

| Rust crate | Responsibility |
| --- | --- |
| compute-core | Protocol types and schemas, settings, keyring, private paths, SQLite lease and event store |
| compute-platform | Native desktop adapters, capture, recording, keyboard, pointer and clipboard |
| compute-inference | Provider requests and image conversion |
| compute-browser-host | Framed native messaging and local relay to the daemon's private browser socket |
| compute-runtime | IPC, queues, dispatch, targets, browser inspection and image processing |
| compute-scripting | Embedded Lua modules, Rust bindings, validation, operations and process supervision |
| compute-cli | Terminal entry point, HTTP routes, MCP catalog and worker entry points |
| compute-desktop | Settings commands, service monitoring, tray, autostart and updater |

## Request flow

CLI flags and Lua tables are converted into v2 requests. A request carries version, session, method, params and optional lease token, operation ID and deadline. IPC uses newline-delimited JSON with a 32 MiB read limit over a per-user Unix socket or Windows named pipe. A lock protects daemon startup.

The listener admits up to 64 clients. Each batch waits for its steps in order. Health and lease calls use a control queue. Model requests have their own executor. Other work runs on one native thread that retains the clipboard owner and input connection. Queues are bounded. A queued request older than 60 seconds expires. Dispatch checks operation cancellation, deadlines and desktop ownership before doing work. The engine resolves references from the session's most recent snapshot. It checks requested focus and records successful desktop events.

## Browser connections

A browser starts a copy of the native host in the compute.rs data directory. A separate daemon listener handles extension handshakes and correlates inspection replies while the desktop queue serializes input. Local management requests use this listener directly. They are absent from the public command registry. Desktop installs include a private, single-use invitation tied to the browser family, chosen destination and access policy. Only an explicit Connect action submits it. It expires after 15 minutes or a daemon restart. Profiles have independent credentials, and each connection has a fresh tab ID namespace. Pairing changes update the policy identifier. Protect the private `browser-links.json` file and extension-local storage as credentials.

[Browser setup and inspection](browser.md) covers profile selection, installation and the development builds.

## Workflows

A foreground command owns its supervisor. Background commands run a separate supervisor and acknowledge startup after taking the operation lock. Workers receive a private temporary job file. A managed lease is renewed while the job runs, except during explicit releases such as approval waits. Completion writes the result before marking the operation terminal. An operation lookup reconciles an abandoned supervisor lock with any saved result.

The Lua runtime is embedded as separate modules loaded with a shared per-worker context. Rust handles JSON, schema validation and native requests. Lua orchestrates higher-level tools and agents. Full Access scripts have the user's privileges. Limited Access scripts receive a separate environment with approved functions and package modules. The daemon independently enforces the target policy.

## Settings

The settings reducer tracks the saved snapshot, draft, pending token action and undo patch. An immediate preference writes only its patch over the saved snapshot. External changes reload automatically unless edits are pending. A full save checks the original snapshot and preserves configuration-only fields. Rust generates tokens, stores them in the OS credential store and copies them on explicit request. The UI receives only authentication status. Failed saves roll back credential and autostart changes. The UI listens for server state events after subscribing and obtains an initial status. Readiness is signaled after app discovery and socket binding. A profile lock and status file coordinate CLI and tray control. The server checks the settings policy and refresh marker before each request and rebuilds its catalog on changes. A policy identifier follows jobs, approval waits and queued steps. See [apps and access](apps.md).

Configuration, database, session references, recordings, managed browser data and operation files live under the v2 home. Stored keys use the OS keyring. For storage and migration details see [migration](migration.md).
