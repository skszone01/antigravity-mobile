# One-click launcher for Antigravity Mobile (Rust)
param(
  [string]$BindHost = "0.0.0.0",
  [int]$Port = 8787,
  [switch]$Rebuild,
  [switch]$RegenPin
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Exe = Join-Path $Root "target\release\antigravity-mobile.exe"

if ($Rebuild -or -not (Test-Path $Exe)) {
  Write-Host "Building Antigravity Mobile (Rust release)..." -ForegroundColor Cyan
  Push-Location $Root
  try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
  } finally {
    Pop-Location
  }
}

$ArgsList = @("--host", $BindHost, "--port", "$Port")
if ($RegenPin) { $ArgsList += "--regen-pin" }

& $Exe @ArgsList
