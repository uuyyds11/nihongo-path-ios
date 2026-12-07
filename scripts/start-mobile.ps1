param(
  [switch]$OpenQrPage,
  [int]$Port = 3081
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
$LogDir = Join-Path $RootDir "logs"
$ServerExe = Join-Path $RootDir "nihongo-path-mobile-server.exe"
$SqliteDll = Join-Path $RootDir "sqlite3.dll"
$OutLog = Join-Path $LogDir "mobile-server.out.log"
$ErrLog = Join-Path $LogDir "mobile-server.err.log"
$LocalUrl = "http://127.0.0.1:$Port"
$HealthUrl = "$LocalUrl/api/health"
$NetInfoUrl = "$LocalUrl/api/network-info"

New-Item -ItemType Directory -Force -Path $LogDir | Out-Null

function Test-Healthy {
  try {
    $res = Invoke-RestMethod -Uri $HealthUrl -TimeoutSec 2
    return ($null -ne $res -and $res.ok -eq $true)
  } catch {
    return $false
  }
}

Write-Host "==============================================" -ForegroundColor Cyan
Write-Host "  Nihongo Path · iOS 移动端 PWA 服务 (端口 $Port)" -ForegroundColor Cyan
Write-Host "==============================================" -ForegroundColor Cyan

if (-not (Test-Healthy)) {
  if (-not (Test-Path -LiteralPath $SqliteDll) -and (Test-Path -LiteralPath "D:\Develop_env\sqlite\sqlite3.dll")) {
    Copy-Item -LiteralPath "D:\Develop_env\sqlite\sqlite3.dll" -Destination $SqliteDll -Force
  }

  Write-Host "[启动] 正在后台启动移动端局域网服务 (0.0.0.0:$Port)..." -ForegroundColor White
  $env:PORT = "$Port"
  $env:BIND_HOST = "0.0.0.0"
  Start-Process -FilePath $ServerExe `
    -WorkingDirectory $RootDir `
    -RedirectStandardOutput $OutLog `
    -RedirectStandardError $ErrLog `
    -WindowStyle Hidden | Out-Null

  $ok = $false
  for ($i = 0; $i -lt 50; $i++) {
    if (Test-Healthy) { $ok = $true; break }
    Start-Sleep -Milliseconds 100
  }
  if (-not $ok) {
    throw "移动端服务未能在 5 秒内就绪，请检查 $ErrLog"
  }
}

$netInfo = Invoke-RestMethod -Uri $NetInfoUrl
Write-Host ""
Write-Host "[成功] 移动端服务已就绪！" -ForegroundColor Green
Write-Host "----------------------------------------------"
Write-Host "iPhone Safari 访问地址: $($netInfo.recommendedUrl)" -ForegroundColor Yellow
Write-Host "电脑本地预览与二维码页: $LocalUrl/me" -ForegroundColor Gray
Write-Host "提示：若 iPhone 同 Wi-Fi 下打不开，请确认 Windows 防火墙允许 nihongo-path-mobile-server.exe 专用网络通信。" -ForegroundColor DarkGray
Write-Host "----------------------------------------------"

if ($OpenQrPage) {
  Start-Process "$LocalUrl/me" | Out-Null
}
