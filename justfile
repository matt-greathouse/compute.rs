set windows-shell := ["pwsh", "-NoLogo", "-Command"]

setup:
    pnpm --dir extension install --frozen-lockfile
    pnpm --dir ui install --frozen-lockfile
    cargo fetch --locked

dev:
    pnpm --dir extension build
    cargo build --locked --workspace
    node ui/dev.mjs

build:
    pnpm --dir extension build
    pnpm --dir ui build
    cargo build --locked --workspace --features compute-desktop/custom-protocol

test:
    pnpm --dir extension test
    cargo test --locked --workspace
    pnpm --dir ui test

check:
    pnpm --dir extension lint
    cargo fmt --all --check
    cargo run --locked -p compute-core --example settings_types -- --check
    cargo clippy --locked --workspace --all-targets -- -D warnings
    pnpm --dir ui lint
    pnpm --dir ui build
    just test

package:
    pwsh -NoProfile -File scripts/package.ps1
