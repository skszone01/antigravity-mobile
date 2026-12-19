# Setup / check Tailscale private VPN mesh for secure 4G/5G access without exposing a public URL
param(
  [int]$Port = 8787
)

$ErrorActionPreference = "Stop"
$ts = Get-Command tailscale -ErrorAction SilentlyContinue

if (-not $ts) {
  Write-Host "Tailscale is not installed." -ForegroundColor Yellow
  Write-Host "Install steps (recommended safest 4G/5G method):" -ForegroundColor Cyan
  Write-Host "  1. On Windows PC:  winget install --id Tailscale.Tailscale" -ForegroundColor White
  Write-Host "  2. On iPhone:      Install 'Tailscale' from the App Store and sign in with the SAME account." -ForegroundColor White
  Write-Host "  3. Re-run this script to get your private Tailscale URL and optional HTTPS cert!" -ForegroundColor White
  exit 1
}

$ip = (& tailscale ip -4 2>$null | Select-Object -First 1)
if (-not $ip) {
  Write-Host "Tailscale is installed but not connected. Open Tailscale and sign in first." -ForegroundColor Yellow
  exit 1
}

Write-Host "Tailscale IPv4: $ip" -ForegroundColor Green
Write-Host "Open on iPhone Safari: http://$ip`:$Port" -ForegroundColor Cyan
Write-Host ""
Write-Host "Optional: Enable private HTTPS (needed if you want full PWA install + Secure cookies):" -ForegroundColor Yellow
Write-Host "  tailscale serve --bg http://127.0.0.1:$Port" -ForegroundColor White
Write-Host "  (Then run start-server.ps1 -BindHost 127.0.0.1 -Port $Port)" -ForegroundColor DarkGray
