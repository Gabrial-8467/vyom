param(
    [string]$ExeName = "vyom"
)

$ErrorActionPreference = "Stop"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "Rust 'cargo' not found in PATH. Install Rust from https://rustup.rs and retry."
}

Write-Host "Building $ExeName.exe with Cargo (release)..."
cargo build --release
if ($LASTEXITCODE -ne 0) {
    throw "cargo build --release failed."
}

if (-not (Test-Path ".\dist")) {
    New-Item -ItemType Directory -Path ".\dist" | Out-Null
}

Copy-Item -Force ".\target\release\$ExeName.exe" ".\dist\$ExeName.exe"

if (-not (Test-Path ".\dist\$ExeName.exe")) {
    throw "Build failed: .\dist\$ExeName.exe was not created."
}

Write-Host "Done. Executable available at .\dist\$ExeName.exe"
