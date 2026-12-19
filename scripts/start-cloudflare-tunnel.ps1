# Start Antigravity Mobile privately on 127.0.0.1 + expose HTTPS URL via Cloudflare Tunnel for iPhone 4G/5G
param(
  [int]$Port = 8787,
  [string]$TunnelName = ""
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Exe = Join-Path $Root "target\release\antigravity-mobile.exe"

if (-not (Test-Path $Exe)) {
  Write-Host "Release binary not found. Building first..." -ForegroundColor Cyan
  Push-Location $Root
  try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
  } finally {
    Pop-Location
  }
}

$cf = Get-Command cloudflared -ErrorAction SilentlyContinue
if (-not $cf) {
  Write-Host "cloudflared is not installed." -ForegroundColor Yellow
  Write-Host "Install quickly with winget:" -ForegroundColor Cyan
  Write-Host "  winget install --id Cloudflare.cloudflared" -ForegroundColor White
  Write-Host ""
  Write-Host "Then re-run this script:" -ForegroundColor Cyan
  Write-Host "  powershell -ExecutionPolicy Bypass -File `"$PSCommandPath`"" -ForegroundColor White
  exit 1
}

Write-Host "Starting Rust server bound ONLY to 127.0.0.1:$Port (protected by PIN + Cloudflare HTTPS)..." -ForegroundColor Green
$ServerProc = Start-Process -FilePath $Exe -ArgumentList @("--host", "127.0.0.1", "--port", "$Port") -PassThru -NoNewWindow

Start-Sleep -Seconds 2
Write-Host ""
Write-Host "Starting Cloudflare Tunnel -> http://127.0.0.1:$Port ..." -ForegroundColor Cyan
Write-Host "Copy the https://*.trycloudflare.com URL onto your iPhone Safari, then Share -> Add to Home Screen." -ForegroundColor Yellow
Write-Host "Security tip: Consider running with --regen-pin or setting a strong 8+ digit PIN in config.json." -ForegroundColor Yellow
Write-Host "Press Ctrl+C to stop both tunnel and server." -ForegroundColor DarkGray
Write-Host ""

try {
  if ($TunnelName -ne "") {
    & cloudflared tunnel run $TunnelName
  } else {
    & cloudflared tunnel --url "http://127.0.0.1:$Port"
  }
} finally {
  if ($ServerProc -and -not $ServerProc.HasExited) {
    Stop-Process -Id $ServerProc.Id -Force -ErrorAction SilentlyContinue
    Write-Host "Stopped Antigravity Mobile server." -ForegroundColor DarkGray
  }
}
