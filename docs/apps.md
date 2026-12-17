# Apps and access in Compute 0.3

Choose an access level under Settings → Permissions and save it. This step is required on upgrades too. Review installed tools in Apps before starting the server.

## One connection

```sh
compute apps list
compute apps info chrome
compute apps refresh
compute server start
```

The final command runs in the foreground. From a second terminal use `compute server status` and `compute server stop`. The tray controls the same server. Quitting Settings leaves it running. There is one listener per Compute data directory. The private desktop daemon remains separate.

Connect MCP clients to `http://127.0.0.1:8787/mcp` by default. Set a bearer token under Server. Every authorized client shares the same permission policy. Address, origin and token changes require a restart. Use Refresh after installing or removing apps and request `tools/list` again in clients that cache tool names. The server checks for catalog changes before each request.

## Access levels

**Full Access** enables desktop control and trusted Lua with your user privileges. Detected integrations start enabled. Turning one off removes its named tools. Generic desktop control can still interact with that program.

**Limited Access** starts with empty lists. Select application executables and exact HTTPS hostnames in Permissions. Saved grants apply to CLI, HTTP, MCP and Lua. Changing grants interrupts running workflows and limits access to prior operation results.

Compute checks foreground process identity before supported input. Limited Access blocks whole-screen captures, recording, clipboard use, general accessibility snapshots, unrestricted inspection and direct model calls. Observation returns verified metadata. Pointer input requires a verified foreground hit at screen coordinates on Windows. Other platforms omit those pointer tools. Plain text and navigation keys require a verified target.

Choose trusted programs. Terminals and editors may run commands themselves. Compute controls its own API calls and cannot contain other applications or prevent the local OS user from editing files. Existing data stays on disk. OS permissions remain separate.

## Built-in tools

| App | Commands and limits |
| --- | --- |
| Desktop | Status, observation, activation and native input. Full Access adds screenshots and visual stability checks. |
| Chrome, Edge, Brave, Chromium | Launch, focus, new tab, URL opening, managed tab listing and switching. Full Access adds navigation and reload. |
| Zen, Firefox | Launch, focus and new tab. Full Access adds URL opening, navigation and reload. |
| Discord | Launch, focus, observe, search and open a channel by name. |
| Steam | Launch, focus, observe, search and open a library page by numeric game ID in `query`. |

Use `compute workflow schema discord` to inspect arguments. For example, MCP exposes `discord.search` and the CLI provides `compute workflow run discord search --query example`. Search requires a recognizable accessible search field. Steam and Discord have no dedicated game launch, purchase or message submission commands. Use Locate in Apps for nonstandard installations.

Browser grants cover browser controls. Website access is separate. Use `desktop.open_website` or `compute browser open --url https://example.org` for an approved site. Compute uses the configured compatible browser, then an available Chrome, Edge, Brave or Chromium installation. Limited Access uses a separate managed profile. It filters tab metadata and verifies the focused destination after opening a site. An unapproved redirect cannot be used for further automation. The browser can still issue requests and follow redirects independently.

## Author a package

Use a directory with `app.toml`, `main.lua` and optional modules in `modules/`.

```toml
id = "hello"
title = "Hello"
kind = "lua"
platforms = ["windows", "macos", "linux"]
```

Copy [hello.lua](../examples/hello.lua) to main.lua. Load a module in modules/helper.lua with `require("helper")`. The manifest ID determines the MCP namespace. Use kind `native` or `browser` with a supported application ID in `target`. For a website use kind `website` and `hosts = ["example.org"]`. All listed hosts must be approved in Limited Access. Website packages require a managed Chromium browser. No site-specific packages ship in 0.3.

Run `compute apps install path/to/app.toml` to copy a trusted package into the profile's apps directory and register it. The installer refuses to overwrite an existing package. Apps → Add Lua app can instead link an existing manifest using its ID, or link a single Lua file. Removing a registration retains the files.

Catalog discovery reads metadata only. Generating schemas runs registered Lua entry points, including at server startup and refresh. Restricted scripts receive the declarative app and schema helpers, JSON, packaged modules, progress, cancellation, approvals and approved Compute requests. Dynamic code loading, raw file and process APIs, sockets, native modules and arbitrary image attachments are unavailable. See [automation](automation.md) for workflow examples.
