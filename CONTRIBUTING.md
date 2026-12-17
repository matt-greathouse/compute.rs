# Contributing to Compute

Install rustup, Node (see .node-version), pnpm (see ui/package.json), PowerShell 7 and the native dependencies in [the platform notes](docs/validation.md). Cargo selects the pinned toolchain. The optional just command runner provides the following shortcuts.

| Task | Command |
| --- | --- |
| Install locked frontend dependencies and fetch crates | `just setup` |
| Start Vite and the desktop app | `just dev` |
| Build CLI and desktop with embedded frontend | `just build` |
| Run workspace and frontend tests | `just test` |
| Run formatting, types, lint, build and tests | `just check` |
| Build local release bundles | `just package` |

Run commands from the repository root. Without just, use the corresponding commands in [justfile](justfile). Quit Compute from the tray to stop the development server. Run `cargo fmt --all` and `pnpm --dir ui exec prettier --write src` before submitting changes.

## Changing a command

1. Define its parameters and register a dotted method in the core protocol. Add the corresponding CLI group and Lua function.
2. Route the command to the appropriate executor. Require desktop ownership for anything that can read or modify the desktop. Recheck target focus before delivery.
3. Test structured errors and successful serialization through the public interface. Add a fixture for any new workflow behavior.
4. Update [automation](docs/automation.md), [migration](docs/migration.md) and the changelog. Regenerate UI types after editing Rust settings with `cargo run -p compute-core --example settings_types`.

Use a temporary COMPUTE_HOME for development. Never use personal keys or real desktop content in fixtures. Native actions must go through platform input. Only use browser inspection for read-only state and geometry. Keep tests that type, click or record on isolated desktops.

Run the full platform matrix for native changes. Only a signed staging workflow should have access to release credentials. Publishing is a separate manual action.
