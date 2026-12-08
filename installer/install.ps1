$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Split-Path -Parent $ScriptDir
$BinDir = Join-Path $env:LOCALAPPDATA "vyom\bin"
$IdeDir = Join-Path $env:LOCALAPPDATA "vyom\ide"

Write-Host "Building Vyom release binary..."
Push-Location $RepoRoot
cargo build --release
Pop-Location

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
New-Item -ItemType Directory -Force -Path $IdeDir | Out-Null

Copy-Item -Force (Join-Path $RepoRoot "target\release\vyom.exe") (Join-Path $BinDir "vyom.exe")
Copy-Item -Force (Join-Path $RepoRoot "ide\vyom_ide.py") (Join-Path $IdeDir "vyom_ide.py")
Copy-Item -Force (Join-Path $RepoRoot "ide\vyom.lang") (Join-Path $IdeDir "vyom.lang")

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (-not $UserPath) { $UserPath = "" }
if ($UserPath.Split(';') -notcontains $BinDir) {
    $NewPath = if ($UserPath) { "$UserPath;$BinDir" } else { $BinDir }
    [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
    Write-Host "Added $BinDir to User PATH (restart terminal to pick it up)."
}

Write-Host "Installed vyom.exe to $BinDir\vyom.exe"
Write-Host "Installed Vyom Desktop IDE to $IdeDir"
Write-Host "Verify with: vyom --version"
