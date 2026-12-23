# 安装 lingxi 配置编辑器（2026-12-24 三页版「灵犀输入法配置」；只装编辑器本体）
# 动作：拷贝编辑器 -> %LOCALAPPDATA%\lingxi\tools\（编辑目标 = 同目录族
#       cloud-llm.conf，服务端现读、保存即生效）。
# 入口：任务栏「中/英」图标右键菜单 →「配置」（输入法自带，免安装）；
#       桌面快捷方式已按主人 12-21 令取消（语言栏菜单验收后撤）。
# 重复执行可更新（重新拷贝覆盖；现役配置 cloud-llm.conf 不受影响）。
$ErrorActionPreference = "Stop"

$srcDir = $PSScriptRoot
$dstDir = Join-Path $env:LOCALAPPDATA "lingxi\tools"
if (-not (Test-Path $dstDir)) { New-Item -ItemType Directory -Path $dstDir -Force | Out-Null }

Copy-Item (Join-Path $srcDir "edit-llm-config.ps1") $dstDir -Force
# 「灵」图标（标题栏左上角+任务栏；2026-12-21 主人令换掉 PowerShell 默认图标）
Copy-Item (Join-Path $srcDir "icon.ico") $dstDir -Force

# 清理历史遗留：旧名/新名桌面快捷方式（入口已收敛到语言栏菜单）
$desktop = [Environment]::GetFolderPath("Desktop")
foreach ($name in @("灵犀云端模型配置.lnk", "灵犀 LLM 平台配置.lnk")) {
    $lnk = Join-Path $desktop $name
    if (Test-Path $lnk) { Remove-Item $lnk -Force; Write-Host "removed  : $lnk" }
}
$deadTemplate = Join-Path $dstDir "llm.json"
if (Test-Path $deadTemplate) { Remove-Item $deadTemplate -Force; Write-Host "removed  : $deadTemplate（已退役，不删 %APPDATA%\lingxi\llm.json 原件）" }

Write-Host "installed: $(Join-Path $dstDir 'edit-llm-config.ps1')"
