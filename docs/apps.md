# Apps and access in Compute 0.3

Choose an access level under Settings → Permissions and save it. This step is required on upgrades too. Review installed tools in Apps before starting the server.

## ChatGPT Desktop

Open compute.rs once and save your permissions. Install the compute.rs plugin in [ChatGPT Desktop](https://help.openai.com/en/articles/20001256-plugins-in-chatgpt). In a local thread ask **@compute.rs check desktop status without taking a screenshot**. Use only trusted plugins and apps. The plugin can invoke enabled tools under your saved permissions. Full Access can expose screen contents and allow native input.

This checkout includes a [local plugin marketplace](https://developers.openai.com/plugins/build/plugins). For development, open the checkout in the desktop client, restart the client and select **compute.rs** in the Plugins directory. You can also register the marketplace from the checkout with `codex plugin marketplace add .` before restarting. Install one copy of the plugin. The local plugin needs a host that can launch `node`.

The desktop app records its sibling CLI's absolute path and SHA-256 in `desktop-cli.json` in the Compute profile. The launcher checks this record and starts `compute server stdio` for the local client. It uses the same app catalog and access checks as HTTP. No port, token, network access or PATH change for the CLI is needed. If you move or update compute.rs, reopen the desktop app to refresh the record. Check that both apps use the same profile if you set `COMPUTE_HOME`.

The HTTP server's Stop button has no effect on local plugin sessions. Disable the plugin in the client to disconnect it. End active tasks separately. After changing permissions or apps, refresh the tool list or open a new local chat. Web and mobile cannot launch this plugin.

## One connection

```sh
compute apps list
compute apps info chrome
compute apps refresh
compute server start
```

The final command runs in the foreground. From a second terminal use `compute server status` and `compute server stop`. The tray controls the same server. Quitting Settings leaves it running. There is one listener per Compute data directory. The private desktop daemon remains separate.

Connect HTTP MCP clients to `http://127.0.0.1:8787/mcp` by default. Open **Connections** to start or stop the server. Copy the displayed MCP address, which follows the running port even when started with `--listen`. Expand a client guide for [Codex](https://developers.openai.com/codex/mcp/), [Claude Code](https://code.claude.com/docs/en/mcp) or another Streamable HTTP client. [ChatGPT on the web](https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt) requires a supported tunnel or remote endpoint. Compute does not edit client configuration.

**Advanced connection settings** lets you change the port, generate a token or enable network access. Local authentication is optional. Without a token, other local processes can use your tools. For a token, select Generate token, save, then use Copy token. Keep the clipboard private. To rotate a stored token, stop the server, regenerate, confirm and save. Restart all affected servers and update clients. Stored credentials are shared across v2 data directories for the OS account. An environment override takes precedence.

Network access listens on all IPv4 interfaces. Saving creates a token when needed. Protect remote traffic with TLS through a trusted proxy. The CLI requires an existing token for a network listener. Every client shares the same permissions. Restart after changing the address, allowed origins or token. Troubleshooting tests the listener or port and opens the log.

Open **Apps** to refresh discovery or run `compute apps refresh`. Select an app to review tools, enable or disable them, or choose a preferred browser. Use Add app to locate a missing program or register a Lua app. Use **Permissions** to grant or remove access to individual executables and HTTPS hostnames. Refresh clients that cache `tools/list` after changes.

## Access levels

**Full Access** enables desktop control and trusted Lua with your user privileges. Detected integrations start enabled. Turning one off removes its named tools. Generic desktop control can still interact with ordinary native programs. Recognized browsers require a connected profile for compute.rs input.

**Limited Access** starts with empty lists. Select application executables and exact HTTPS hostnames in Permissions. Saved grants apply to CLI, HTTP, MCP and Lua. Changing grants interrupts running workflows and limits access to prior operation results.

Compute checks foreground process identity before supported input. Limited Access blocks whole-screen captures, recording, clipboard use, general accessibility snapshots, unrestricted inspection and direct model calls. Observation returns verified metadata. Native application pointer input requires a verified foreground hit on Windows. Browser input has additional page checks on supported platforms. Plain text and navigation keys require a verified target.

Choose trusted programs. Terminals and editors may run commands themselves. Compute controls its own API calls and cannot contain other applications or prevent the local OS user from editing files. Existing data stays on disk. OS permissions remain separate.

## Built-in tools

| App | Commands and limits |
| --- | --- |
| Desktop | Status, observation, activation and native input. Full Access adds screenshots and visual stability checks. |
| Chrome, Zen, Edge, Brave, Chromium, Firefox | Focus a paired browser, open and switch tabs, inspect approved pages and open URLs. Full Access adds navigation and reload. |
| Discord | Launch, focus, observe, search and open a channel by name. |
| Steam | Launch, focus, observe, search and open a library page by numeric game ID in `query`. |
| Amazon.com | Search, read product details and reviews, view the active cart and add an exact variant. |

Use `compute workflow schema discord` to inspect arguments. For example, MCP exposes `discord.search` and the CLI provides `compute workflow run discord search --query example`. Search requires a recognizable accessible search field. Steam and Discord have no dedicated game launch, purchase or message submission commands. Use Locate in Apps for nonstandard installations.

Browser grants cover browser controls. Website access is separate. Use `desktop.open_website` or `compute browser open --url https://example.org` for an approved site. [Install the extension](browser.md) for the chosen browser. Compute filters tab metadata and verifies the destination after navigation. If that profile is offline, the request fails. The browser can still issue requests and follow redirects independently.

## Amazon.com

Open **Apps → Websites → Amazon.com**. Use **Browser settings** to connect the [current extension](browser.md) in the preferred browser. Reload an older extension after updating Compute to get grouped page inspection. Amazon uses the browser's selected profile, including its sign-in, location and existing cart. Changing the preferred browser can change which cart you see.

In Limited Access, allow the exact website `www.amazon.com` under **Permissions** for the four read commands. Also allow the preferred browser executable to enable `add_to_cart`. Save changes and refresh cached MCP tools. Full Access includes all five commands. No separate package installation is required.

```sh
compute workflow schema amazon
compute --json workflow run amazon search --query "ceramic coffee dripper" --limit 5
compute --json workflow run amazon get_product --product ASIN_FROM_SEARCH
compute --json workflow run amazon get_reviews --product ASIN_FROM_SEARCH --page 2
compute --json workflow run amazon view_cart
```

Replace `ASIN_FROM_SEARCH` with the ten-character ASIN or an HTTPS Amazon.com product URL. Search and reviews default to page 1 and return up to 20 products or 10 reviews respectively. Increase `limit` to see more of the same page. Use `has_next` to request another Amazon page. A `partial` result indicates truncation or incomplete extraction. Prices and delivery estimates reflect displayed text. Optional fields may be absent.

The app reuses the focused Amazon tab when possible. With permission to control the browser, it types queries in Amazon’s search box and follows matching product, review, pagination and cart links. It checks the destination before clicking and waits for the requested page. It can open a URL in a new tab when there is no suitable link or browser input is unavailable. An unverified click or unexpected navigation stops the command.

On pages with **Load more reviews**, the app reuses reviews already displayed and loads missing groups with native scrolling and clicks. Each page contains up to ten reviews, with a maximum of 100 across all pages. In Limited Access, allow the preferred browser executable to use this navigation.

**Adding items changes the selected profile’s cart immediately.** For example, `compute workflow run amazon add_to_cart --product EXACT_ASIN --quantity 2` adds two units to the existing quantity. Use the specific size or color ASIN. The command reads the cart first. In Full Access, it can use Back to return to the product or search results after following the cart link in the same tab. It checks the product and its one-time purchase option, clicks Add to Cart once, then reopens the cart to verify the change. If verification fails or the operation is interrupted, inspect the cart before retrying. The app never checks out.

MCP names are `amazon.search`, `amazon.get_product`, `amazon.get_reviews`, `amazon.view_cart` and `amazon.add_to_cart`. The app targets English US desktop pages and requires browser focus. Complete sign-in and verification prompts yourself. Unsupported layouts, unavailable offers or ambiguous variations can prevent an action. Search terms, products and cart contents can appear in local operation history.

## Author a package

Use a directory with `app.toml`, `main.lua` and optional modules in `modules/`.

```toml
id = "hello"
title = "Hello"
kind = "lua"
platforms = ["windows", "macos", "linux"]
```

Copy [hello.lua](../examples/hello.lua) to main.lua. Load a module in modules/helper.lua with `require("helper")`. The manifest ID determines the MCP namespace. Use kind `native` or `browser` with a supported application ID in `target`. For a website use kind `website` and `hosts = ["example.org"]`. All listed hosts must be approved in Limited Access. Website packages require a supported browser with a paired profile. The built-in `amazon` ID is reserved. Older registrations with that name move to `local_amazon` or a numbered alias.

Run `compute apps install path/to/app.toml` to copy a trusted package into the profile's apps directory and register it. The installer refuses to overwrite an existing package. Apps → Add Lua app can instead link an existing manifest using its ID, or link a single Lua file. Removing a registration retains the files.

Catalog discovery reads metadata only. Generating schemas runs registered Lua entry points, including at server startup and refresh. Restricted scripts receive the declarative app and schema helpers, JSON, packaged modules, progress, cancellation, approvals and approved Compute requests. Dynamic code loading, raw file and process APIs, sockets, native modules and arbitrary image attachments are unavailable. See [automation](automation.md) for workflow examples.
