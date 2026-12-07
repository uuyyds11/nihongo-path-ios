Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
Set-Location $RootDir

Write-Host "=====================================================" -ForegroundColor Cyan
Write-Host "  Nihongo Path · 云端编译 iOS 离线 .ipa 安装包助手" -ForegroundColor Cyan
Write-Host "=====================================================" -ForegroundColor Cyan
Write-Host "说明：本脚本会将当前 Tauri v2 工程推送到你的 GitHub 仓库（支持私有仓库），" -ForegroundColor Gray
Write-Host "触发 GitHub Actions (macos-15 + Xcode) 自动编译出免证书版 .ipa 文件。" -ForegroundColor Gray
Write-Host ""

$repoUrl = Read-Host "请输入你在 GitHub 新建的空仓库地址 (例如 https://github.com/你的名字/nihongo-ios.git)"
if ([string]::IsNullOrWhiteSpace($repoUrl)) {
  Write-Host "[已取消] 未输入仓库地址。" -ForegroundColor Yellow
  exit 0
}

if (-not (Test-Path -LiteralPath (Join-Path $RootDir ".git"))) {
  git init
}

git branch -M main
git add .
git status --short
$hasChanges = git status --porcelain
if ($hasChanges) {
  git commit -m "feat: Nihongo Path Tauri v2 offline iOS app"
}

$remotes = git remote
if ($remotes -contains "origin") {
  git remote set-url origin $repoUrl.Trim()
} else {
  git remote add origin $repoUrl.Trim()
}

Write-Host ""
Write-Host "[推送] 正在上传代码至 GitHub 触发 macOS Xcode 编译流水线..." -ForegroundColor Cyan
git push -u origin main --force

$actionsUrl = ($repoUrl.Trim() -replace "\.git$", "") + "/actions"
Write-Host ""
Write-Host "[成功] 已触发云端打包！约 4~6 分钟后前往以下页面下载 NihongoPath-iOS-Offline-IPA：" -ForegroundColor Green
Write-Host $actionsUrl -ForegroundColor Yellow
Start-Process $actionsUrl | Out-Null
