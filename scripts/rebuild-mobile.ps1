param(
  [switch]$SkipRestart
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
$WebDir = Join-Path $RootDir "web"
$ServerDir = Join-Path $RootDir "server"

& (Join-Path $PSScriptRoot "stop-mobile.ps1")

Write-Host "[1/2] 正在打包 iOS PWA 前端产物..." -ForegroundColor Cyan
Push-Location $WebDir
try {
  npm run build
} finally {
  Pop-Location
}

Write-Host "[2/2] 正在编译移动端 Rust 服务端..." -ForegroundColor Cyan
$env:RUSTUP_HOME = "D:\Develop_env\rust\rustup"
$env:CARGO_HOME = "D:\Develop_env\rust\cargo"
$env:SQLITE3_LIB_DIR = "D:\Develop_env\sqlite"
$selfContained = "D:\Develop_env\rust\rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"
$env:PATH = "D:\Develop_env\rust\cargo\bin;$selfContained;D:\Develop_env\sqlite;$env:PATH"

Push-Location $ServerDir
try {
  cargo build --release
} finally {
  Pop-Location
}

Copy-Item -LiteralPath (Join-Path $ServerDir "target\release\nihongo-path-mobile-server.exe") `
  -Destination (Join-Path $RootDir "nihongo-path-mobile-server.exe") -Force

Write-Host "[完成] 移动端编译更新完成！" -ForegroundColor Green
if (-not $SkipRestart) {
  & (Join-Path $PSScriptRoot "start-mobile.ps1") -OpenQrPage
}
