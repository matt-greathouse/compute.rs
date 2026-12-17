# Inspect the installer without installing it, then run only a trusted local example.
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$version = ((cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json).packages | Where-Object name -eq "compute-desktop").version
$dist = Join-Path $root "dist/v$version"
$msi = @(Get-ChildItem $dist -Filter "*.msi")
if ($msi.Count -ne 1) { throw "Expected one MSI in dist" }
$installer = New-Object -ComObject WindowsInstaller.Installer
$database = $installer.OpenDatabase($msi[0].FullName, 0)
$view = $database.OpenView("SELECT FileName FROM File")
$view.Execute()
$names = while ($row = $view.Fetch()) { ($row.StringData(1) -split '\|')[-1] }
$view.Close()
foreach ($name in 'compute.exe', 'compute-browser-host.exe', 'compute-desktop.exe') {
    if ($name -notin $names) { throw "MSI missing $name" }
}

$stage = Join-Path $root ("target/package/check-" + [guid]::NewGuid())
Expand-Archive -LiteralPath "$dist/compute-windows-x64.zip" -DestinationPath $stage
foreach ($name in 'compute.exe', 'compute-browser-host.exe', 'compute-desktop.exe','docs/migration.md','docs/protocol.md','examples/hello.lua') {
    if (!(Test-Path -LiteralPath "$stage/$name" -PathType Leaf)) { throw "ZIP missing $name" }
}
$variables = @{}
foreach ($name in "COMPUTE_HOME","COMPUTE_SESSION","COMPUTE_TOKEN","COMPUTE_LOG") {
    $variables[$name] = [Environment]::GetEnvironmentVariable($name)
}
Push-Location $stage
try {
    $env:COMPUTE_HOME = Join-Path $stage "data"
    $env:COMPUTE_LOG = "off"
    $env:COMPUTE_SESSION = "portable"
    $env:COMPUTE_TOKEN = $null
    $desktop=Start-Process -FilePath "$stage/compute-desktop.exe" -ArgumentList "--smoke-test" -PassThru -WindowStyle Hidden
    if (!$desktop.WaitForExit(30000)) {
        $desktop.Kill()
        throw "Settings timed out during startup"
    }
    if ($desktop.ExitCode -ne 0) { throw "Settings failed to start ($($desktop.ExitCode))" }
    $registration = Get-Content -Raw -LiteralPath "$env:COMPUTE_HOME/desktop-cli.json" | ConvertFrom-Json
    if ($registration.path -ne (Resolve-Path ./compute.exe).Path -or $registration.sha256 -ne (Get-FileHash ./compute.exe).Hash) {
        throw "Settings did not register the packaged CLI for ChatGPT Desktop"
    }
    if ((.\compute.exe --version) -ne "compute $version") { throw "Unexpected CLI version" }
    New-Item -Force -ItemType Directory -Path $env:COMPUTE_HOME | Out-Null
    $fresh = .\compute.exe --json config show | ConvertFrom-Json
    if ($fresh.data.access -ne 'unconfigured') { throw "Fresh profile must require an access choice" }
    Set-Content -Path "$env:COMPUTE_HOME/config.toml" -Value "access='limited'"
    $limited = .\compute.exe --json workflow schema desktop | ConvertFrom-Json
    if (!$limited.data.commands.observe -or $limited.data.commands.wait_stable) { throw "Unexpected Limited Access catalog" }
    Set-Content -Path "$env:COMPUTE_HOME/config.toml" -Value "access='full'"
    $schema = .\compute.exe --json workflow schema desktop | ConvertFrom-Json
    if (!$schema.data.commands.status -or !$schema.data.commands.click) { throw "Bundled workflow schema failed" }
    $job = .\compute.exe --json workflow run examples/hello.lua greet --async --name Ada | ConvertFrom-Json
    $answer = .\compute.exe --json operation result $job.data.id --wait 15 | ConvertFrom-Json
    if ($answer.data.result.greeting -ne "Hello, Ada!") { throw "Portable app execution failed" }
    $lease = .\compute.exe --json session status | ConvertFrom-Json
    if ($lease.data.active -ne $false) { throw "Lease leaked after execution" }
    Write-Output "MSI and ZIP include all three binaries. Settings startup, bundled schema, portable worker, async result and lease release passed."
} finally {
    try {
        if (Test-Path -LiteralPath "$stage/data/daemon.id") { .\compute.exe --json daemon stop }
    } finally {
        Pop-Location
        foreach ($name in $variables.Keys) {
            [Environment]::SetEnvironmentVariable($name, $variables[$name])
        }
    }
}
