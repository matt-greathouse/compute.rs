# Install the compute.rs browser extension

In **Settings → Apps**, choose your browser and click **Install in Chrome**, **Install in Zen** or the equivalent button for your browser. Save an access level under **Permissions** first. The app prepares the files, registers its local helper and opens the browser and extension folder. The HTTP server can stay off.

1. Finish loading the extension in your browser. If the installation page didn't open, use the address below. The app's **Copy path** button lets you paste the exact directory or file into the chooser.
   - **Chrome, Edge, Brave and Chromium** — Open the browser's Extensions page (for Chrome, `chrome://extensions`). Turn on **Developer mode**, choose **Load unpacked** and select the folder the app opened.
   - **Zen and Firefox** — Go to `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on** and open `manifest.json` in that folder. Temporary add-ons need reloading after a browser restart.
2. Open the compute.rs extension in the browser and choose **Connect** within 15 minutes. This approves the connection and selects it in the app. If setup expires, repeat the install step. For this flow, use the files the desktop app prepared. The standalone ZIPs use the manual steps below.

**Install in Chrome** uses your usual browser profile. To keep sign-ins and cookies separate, choose **More options → Install separately** and load the extension in the separate window it opens. Full and Limited Access use distinct separate profiles. Your usual profile can remain connected across access level changes.

Use **Pause** in the extension to suspend control until you choose **Resume**. Use **Disconnect** in the extension or in Settings to remove the connection. If you have multiple profiles, **Use this** switches the default for that browser.

## Optional command-line setup

```sh
pnpm --dir extension install --frozen-lockfile
pnpm --dir extension build
cargo build --locked -p compute-cli -p compute-browser-host
```

Use the CLI from `target/debug` with the matching host next to it. See the [desktop build instructions](../README.md#build) for Settings. If an older daemon is running, stop it before switching builds.

```sh
compute browser setup --browser chrome
compute browser setup --browser zen
compute browser launch --browser zen --profile isolated
```

Load `extension/dist/chromium` or `extension/dist/firefox/manifest.json` using the browser steps above. Choose **Connect** in the extension and expand **Command-line setup**. Replace the example codes below with the ones from the respective popups within five minutes.

```sh
compute browser pair --browser zen --profile isolated --code 123abc456d
compute browser pair --browser chrome --profile personal --code 987abc654d
compute browser select --browser chrome --profile personal
compute browser profiles --browser chrome
compute browser status --browser zen
compute browser inspect --browser chrome --op page
compute browser inspect --browser chrome --op elements --selector "a,button"
compute browser inspect --browser zen --op rect --selector "main"
compute workflow run zen list_tabs
```

Use `compute browser unpair --browser chrome --profile personal` to disconnect. Removing the helper registration with `compute browser remove --browser zen` affects browsers sharing that registration, including Firefox. Revoke connections separately. Repeat setup to refresh the helper. One registration points at one compute.rs data directory at a time.

## Access and inspection

The extension requests HTTP and HTTPS host access, tabs, storage, alarms for reconnects and native messaging. Only the paired daemon can request inspection. The extension reads top-level documents, excludes private windows and never executes a supplied script. The selected profile must be connected even for generic compute.rs mouse and keyboard input to a recognized browser. Trusted Full Access code and programs running outside the compute.rs input API retain their OS privileges.

Limited Access requires exact approved HTTPS hosts. Website grants permit opening approved URLs and structured queries. For named browser tools and page input, also grant the browser executable. Generic browser input requires a verified foreground document. Typing requires an editable field. Clicks and scrolling require an identifiable page rectangle. Address-bar entry and tab shortcuts are reserved for dedicated browser tools. An unapproved redirect blocks further automation. These checks do not filter network requests.

`browser.inspect` accepts `op` values `page`, `title`, `url`, `focus`, `text`, `elements`, `records` and `rect`. Use an optional CSS `selector` for elements or the first matching rectangle. Results use CSS viewport coordinates and include `screen_rect` when native document geometry can be verified. Pass a returned `target_id` to inspect a specific tab. IDs expire on reconnect. The Lua equivalent is `ac.browser.inspect("elements", {selector="button"})`. Full Access also recognizes the legacy expressions `document.title`, `location.href`, `window.location.href` and `document.hasFocus()`. Replace other scripts with structured operations. Remote debugging ports and browser context IDs are no longer supported.

If a browser cannot be identified, locate the actual executable in Apps. Browser-restricted pages, inaccessible frames, ambiguous windows, unsupported accessibility trees and missing native permissions can prevent verification. Native pointer checks use Windows hit testing, macOS Accessibility or Linux X11. Wayland pointer delivery is unavailable when the recipient cannot be identified. Sandboxed browser packages may require additional native messaging integration.

### Grouped reads and guarded clicks

Use `records` to read related fields within each visible container. In Full Access Lua or a built-in workflow, use the tab ID returned by `browser.open`.

```lua
local result = ac.browser.inspect("records", {
  target_id = tab.target_id, target_focused = true,
  selector = "article",
  fields = { card = ":scope", title = "h2", link = "a[href]", image = "img" },
})
assert(result.ok)
local page = result.data.value
for _, row in ipairs(page.rows) do
  if row.link then print(row.link.href) end
end
```

Each field returns the first visible match with its CSS rectangle and applicable text, label, HTTP(S) link or image, ASIN and selected or disabled state. Missing fields are omitted. Use `:scope` for the container. Each query accepts up to 24 fields and returns up to 100 rows within a 512 KiB payload budget. Check `page.truncated` for omitted rows and `node.truncated` for text over 8,192 characters or labels over 512 characters.

For native mouse input, use the verified `screen_rect` and pass `browser_target = {target_id = tab.target_id, document = page.document, selector = "button.add"}`. Compute checks the tab and document throughout the movement. The optional selector checks that the pointer hits the control or a descendant at the destination and again before pressing the button. For native keyboard input, supply the same target with a selector for the editable field. Compute checks that the field still has focus before each character or key chord. Existing profile, host and executable checks still apply.

## Automated checks

```sh
pnpm --dir extension lint
pnpm --dir extension test
node extension/tests/bridge.mjs
```

The last command requires the debug CLI and host. It creates a temporary compute.rs data directory and uses simulated extension messages without installing anything in your browser. Regenerate the protocol types after Rust changes with `cargo run -p compute-core --example settings_types`.
