param([switch]$RunTests)

$ErrorActionPreference = 'Stop'
$toolsRoot = Join-Path $PSScriptRoot '.build-tools'
$env:CARGO_HOME = Join-Path $toolsRoot 'cargo'
$env:RUSTUP_HOME = Join-Path $toolsRoot 'rustup'
$env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
if (-not $env:TAURI_SIGNING_PRIVATE_KEY) {
    $releaseKey = Join-Path $PSScriptRoot '.release-keys\routelab.key'
    if (-not (Test-Path -LiteralPath $releaseKey)) { throw 'Set TAURI_SIGNING_PRIVATE_KEY or restore .release-keys\routelab.key.' }
    $env:TAURI_SIGNING_PRIVATE_KEY = $releaseKey
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''
}

$vsRoot = Join-Path $toolsRoot 'BuildTools'
Import-Module (Join-Path $vsRoot 'Common7\Tools\Microsoft.VisualStudio.DevShell.dll')
Enter-VsDevShell -VsInstallPath $vsRoot -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64'

Push-Location (Join-Path $PSScriptRoot 'rust-proxy-manager')
try {
    npm.cmd ci --no-audit --no-fund
    if ($LASTEXITCODE -ne 0) { throw 'Dependency installation failed.' }

    if ($RunTests) {
        npm.cmd run build
        if ($LASTEXITCODE -ne 0) { throw 'Frontend build failed.' }
        node --test scripts/release.test.mjs
        if ($LASTEXITCODE -ne 0) { throw 'Release manifest tests failed.' }
        cargo test --release --locked --no-default-features --features desktop,custom-protocol --manifest-path src-tauri/Cargo.toml
        if ($LASTEXITCODE -ne 0) { throw 'RouteLab tests failed.' }
    }
    # Always leave the production binary last; a plain cargo test can rebuild
    # the binary without Tauri's bundled-asset feature.
    npm.cmd run tauri -- build -- --locked
    if ($LASTEXITCODE -ne 0) { throw 'RouteLab build failed.' }
    & (Join-Path $PSScriptRoot 'rust-proxy-manager\scripts\verify-admin.ps1') -ExePath 'src-tauri\target\release\routelab.exe'
} finally {
    Pop-Location
}
