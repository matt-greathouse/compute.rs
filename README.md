# compute.rs

<img src="ui/mark.svg" alt="compute.rs Cutline logo" width="88">

**Compute** lets you publish desktop workflows as typed Lua commands, run them from a terminal and expose them over HTTP and MCP. Its Rust daemon serializes native desktop actions. A Tauri tray application manages apps, permissions and assistant connections.

This is a pre-release rewrite of [computer.cpp](https://github.com/matt-greathouse/computer.cpp). See [migration](docs/migration.md), [automation](docs/automation.md) and the [platform and validation matrix](docs/validation.md) before using it with existing workflows.

Version 0.3 provides one server for desktop, browser and application tools. See [apps and permissions](docs/apps.md), [the command reference](docs/protocol.md) and [changelog](CHANGELOG.md).

Browser controls require a [connected compute.rs extension](docs/browser.md) in each profile.

The built-in [Amazon.com app](docs/apps.md#amazoncom) uses the preferred browser to search products, read reviews, view the cart and add exact variants.

## Use ChatGPT Desktop

1. Open the compute.rs desktop app. In **Permissions**, save an access level and review enabled apps. Limited Access lets you choose individual programs and websites.
2. Install the **compute.rs** plugin in ChatGPT Desktop from a source you trust. For development, use the [included marketplace](docs/apps.md#chatgpt-desktop).
3. In a new local chat, try **@compute.rs check desktop status without taking a screenshot**.

The plugin starts the local CLI automatically. Leave the HTTP server off. Tool results go to the chat and can include screenshots in Full Access.

## Try a local example

On Windows, extract the entire portable archive and run `compute-desktop.exe` to open Settings. Keep `compute.exe` and `compute-browser-host.exe` next to it. Run `.\compute.exe` in PowerShell or put its folder on PATH. On macOS the executables are inside the app bundle under `Contents/MacOS`.

Choose and save an access level under Settings → Permissions first. Open Apps to review the detected tools. For HTTP clients, start the server in Connections and copy the MCP address.

From a checkout with the CLI on PATH, these commands use a local example that needs no model, browser or desktop input.

```sh
compute --help
compute apps list
compute --json workflow schema examples/hello.lua
compute --json workflow run examples/hello.lua greet --name Ada
compute --json workflow schema desktop
compute daemon stop
```

The bundled desktop app is enabled by default. Running it can control the computer. Grant only the permissions you intend to use. Only run or register Lua files you trust. Generating a schema runs top-level Lua. In Full Access, even a dry run can access files and start programs.

## Build

Install rustup (the Rust version is pinned in this repository) and the native toolchain for your OS. Windows uses the MSVC target with Visual Studio C++ Build Tools and WebView2. macOS requires Xcode command line tools. Linux dependencies are listed in [CI](.github/workflows/ci.yml). The CLI embeds Lua 5.4 and the default app.

```sh
cargo build --locked -p compute-cli
cargo run -p compute-cli -- --json apps list
```

For the desktop app install Node 24 and pnpm 11. Run these commands from the repository root.

```sh
pnpm --dir ui install --frozen-lockfile
pnpm --dir ui build
pnpm --dir extension install --frozen-lockfile
pnpm --dir extension build
cargo build --locked --workspace --features compute-desktop/custom-protocol
```

Launch `target/debug/compute-desktop` (with `.exe` on Windows). For live frontend development use `just dev`. See [contributing](CONTRIBUTING.md) for the equivalent commands and [architecture](docs/architecture.md) for the request flow. A release package can be produced with PowerShell 7 using `./scripts/package.ps1`.

## Settings and privacy

Use `compute config path` to find the per-user TOML file and `compute config init` to write defaults once. Set `COMPUTE_HOME` to select an isolated data directory. Configure optional [model profiles and providers](docs/automation.md#models-and-storage) in TOML. Existing credentials remain in the OS credential store. The [Connections](docs/apps.md#one-connection) page manages the server. Environment overrides include `COMPUTE_KEY_LOCAL` for the provider named local and `COMPUTE_SERVER_TOKEN` for HTTP.

The local server defaults to 127.0.0.1 on port 8787. A bearer token is required for network listeners. Set one for local use too when other users or processes can reach the machine. Use a protected transport for remote access. MCP clients can invoke every enabled and permitted app, including native desktop actions. Model requests may transmit screen content to a configured provider. Treat local traces, screenshots, operation results and recordings as sensitive.

## Tests

```sh
cargo fmt --all --check
cargo run --locked -p compute-core --example settings_types -- --check
pnpm --dir ui lint
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
pnpm --dir ui test
```

Tests use temporary workspaces, mocked model responses, Lua fixtures and local HTTP servers. See the platform matrix for checks requiring an interactive session.

## License

MIT. The Lua automation helpers, test cases and examples incorporate work from computer.cpp contributors. See [LICENSE](LICENSE).
