# Run from a checkout with a locked pnpm install and stable Rust available.
param([switch]$SkipBuild,[switch]$SignUpdates)
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $target = ((rustc -vV | Select-String '^host: ').Line -split ' ')[1]
    $bin = if ($IsWindows) { "compute.exe" } else { "compute" }
    $format = if ($IsWindows) { "msi" } elseif ($IsMacOS) { "app" } else { "appimage" }
    if ($SignUpdates -and (!$env:COMPUTE_UPDATE_PUBLIC_KEY -or !$env:TAURI_SIGNING_PRIVATE_KEY)) {
        throw "Update signing keys must be supplied by the release environment."
    }
    if (!$SkipBuild) {
        pnpm --dir ui install --frozen-lockfile
        pnpm --dir ui build
        pnpm --dir extension install --frozen-lockfile
        pnpm --dir extension build
        cargo build --locked --workspace --release --features compute-desktop/custom-protocol
    }
    $out = Join-Path $root "target/release"
    $stage = Join-Path $root "target/package"
    $version = ((cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json).packages | Where-Object name -eq "compute-desktop").version
    $dist = Join-Path $root "dist/v$version"
    New-Item -Path $dist,$stage -ItemType Directory -Force | Out-Null
    $plugin = Join-Path $stage "compute-rs-$([guid]::NewGuid()).zip"
    [System.IO.Compression.ZipFile]::CreateFromDirectory("$root/plugins/compute-rs", $plugin)
    Move-Item -LiteralPath $plugin -Destination "$dist/compute-rs.zip" -Force
    $sidecar = Join-Path $stage "compute"
    $extension = if ($IsWindows) { ".exe" } else { "" }
    Copy-Item -LiteralPath (Join-Path $out $bin) -Destination "$sidecar-$target$extension" -Force
    $hostSidecar = Join-Path $stage "compute-browser-host"
    Copy-Item -LiteralPath "$out/compute-browser-host$extension" -Destination "$hostSidecar-$target$extension" -Force
    foreach ($family in "chromium", "firefox") {
        Compress-Archive -Path "$root/extension/dist/$family/*" -DestinationPath "$dist/compute-$family.zip" -Force
    }
    $config = @{version=$version;bundle=@{externalBin=@($sidecar,$hostSidecar);createUpdaterArtifacts=[bool]$SignUpdates}}
    $cfg = Join-Path $stage "bundle.json"
    $config | ConvertTo-Json -Depth 5 | Set-Content $cfg -Encoding utf8
    if ($IsWindows) {
        $items = @("$out/compute.exe","$out/compute-browser-host.exe","$out/compute-desktop.exe","LICENSE","README.md","CHANGELOG.md","CONTRIBUTING.md","docs","examples")
        Compress-Archive -LiteralPath $items -DestinationPath "$dist/compute-windows-x64.zip" -Force
    }
    Set-Location crates/desktop
    $tauri = if ($IsWindows) {"../../ui/node_modules/.bin/tauri.cmd"} else {"../../ui/node_modules/.bin/tauri"}
    $started = (Get-Date).AddSeconds(-2)
    & $tauri bundle --ci --features custom-protocol --bundles $format --config $cfg
    Set-Location $root
    if ($IsMacOS) {
        & ditto -c -k --keepParent "$out/bundle/macos/compute.rs.app" "$dist/compute-macos-arm64.zip"
    }
    Get-ChildItem "$out/bundle" -Recurse -File | Where-Object { $_.LastWriteTime -ge $started -and $_.Name -match '\.(msi|AppImage|app\.tar\.gz)(\.sig)?$' -and $_.FullName -notmatch '[\\/]wix[\\/]' } | Copy-Item -Destination $dist -Force
    Get-ChildItem $dist -File
    if ($env:GITHUB_OUTPUT) { "dist=$dist" | Add-Content $env:GITHUB_OUTPUT }
} finally {
    Pop-Location
}
