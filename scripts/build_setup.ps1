param(
    [string]$InnoCompiler = "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $InnoCompiler)) {
    throw "Inno Setup compiler not found at '$InnoCompiler'. Install Inno Setup 6 and retry."
}

Write-Host "Step 1/2: Building vyom.exe..."
& ".\scripts\build_exe.ps1" -ExeName "vyom"

Write-Host "Step 2/2: Building installer (vyom-setup-x64.exe)..."
& $InnoCompiler ".\installer\vyom.iss"

if (-not (Test-Path ".\dist\vyom-setup-x64.exe")) {
    throw "Setup build failed: .\dist\vyom-setup-x64.exe was not created."
}

Write-Host "Done. Installer available at .\dist\vyom-setup-x64.exe"
