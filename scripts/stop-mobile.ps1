param(
  [int]$Port = 3081
)

$ErrorActionPreference = "Stop"
$stopped = $false

$conns = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue
if ($conns) {
  $pids = $conns | Select-Object -ExpandProperty OwningProcess -Unique | Where-Object { $_ -gt 0 }
  foreach ($procId in $pids) {
    $proc = Get-Process -Id $procId -ErrorAction SilentlyContinue
    if ($proc) {
      Write-Host "正在停止移动端服务 ($($proc.ProcessName), PID: $procId)..." -ForegroundColor Yellow
      Stop-Process -Id $procId -Force
      $stopped = $true
    }
  }
}

$extra = Get-Process -Name "nihongo-path-mobile-server" -ErrorAction SilentlyContinue
foreach ($p in $extra) {
  Stop-Process -Id $p.Id -Force
  $stopped = $true
}

if ($stopped) {
  Write-Host "[已停止] iOS 移动端后台服务已关闭（不影响 3080 端口的桌面端）。" -ForegroundColor Green
} else {
  Write-Host "[提示] 当前没有正在运行的移动端服务。" -ForegroundColor Cyan
}
