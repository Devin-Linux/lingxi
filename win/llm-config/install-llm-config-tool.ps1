# 安装 lingxi LLM 平台配置工具（FEATURES A4 配套；本地大模型开关已并入编辑器）
# 动作：① 拷贝编辑器 + 模板 -> %LOCALAPPDATA%\lingxi\tools\
#       ② 桌面建快捷方式"灵犀 LLM 平台配置" -> 编辑器（GUI，含本地大模型开关）
#       ③ 清理历史遗留：独立的"灵犀 本地大模型开关"快捷方式/脚本（2026-11-05 并入）
# 重复执行可更新（重新拷贝覆盖；已保存的用户配置在 %APPDATA%\lingxi\llm.json 不受影响）
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms

$srcDir = $PSScriptRoot
$dstDir = Join-Path $env:LOCALAPPDATA "lingxi\tools"
if (-not (Test-Path $dstDir)) { New-Item -ItemType Directory -Path $dstDir -Force | Out-Null }

Copy-Item (Join-Path $srcDir "edit-llm-config.ps1") $dstDir -Force
Copy-Item (Join-Path $srcDir "llm.json") $dstDir -Force

$editor = Join-Path $dstDir "edit-llm-config.ps1"

$desktop = [Environment]::GetFolderPath("Desktop")
$shell = New-Object -ComObject WScript.Shell

$lnkPath = Join-Path $desktop "灵犀 LLM 平台配置.lnk"
$lnk = $shell.CreateShortcut($lnkPath)
$lnk.TargetPath = "powershell.exe"
$lnk.Arguments = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$editor`""
$lnk.WorkingDirectory = $dstDir
$lnk.Description = "灵犀 LLM 平台配置 + 本地大模型开/关"
$lnk.Save()

# 历史遗留清理（开关并入编辑器后的独立快捷方式/脚本）
$legacyLnk = Join-Path $desktop "灵犀 本地大模型开关.lnk"
if (Test-Path $legacyLnk) { Remove-Item $legacyLnk -Force; Write-Host "removed  : $legacyLnk" }
$legacyScript = Join-Path $dstDir "toggle-local-llm.ps1"
if (Test-Path $legacyScript) { Remove-Item $legacyScript -Force; Write-Host "removed  : $legacyScript" }

Write-Host "installed: $editor"
Write-Host "shortcut : $lnkPath"
