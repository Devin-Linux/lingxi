# One-shot PF-root corpse cleanup (2026-11-06, A6 兼容清理):
# launcher 退场战与改名部署留下的历代 .stale 尸体，早已无回滚需求。
# .orig.dll = 2023 官方 DLL 备份（deploy-patched-dll.ps1 遗产，脚本已退役；
# 回滚官方版 = 重跑官方安装器）。现役文件一概不动。
$ErrorActionPreference = 'Continue'
$pf = 'C:\Program Files (x86)\PIME'
$log = 'C:\Users\Public\lingxi\cleanup-pf-stale.log'
Remove-Item $log -ErrorAction SilentlyContinue
function Note($m) { Add-Content $log $m }

$targets = @(
    "$pf\PIMELauncher.stale-*.exe",
    "$pf\x64\PIMETextService.stale-*.dll",
    "$pf\x64\PIMETextService.orig.dll",
    "$pf\x86\PIMETextService.stale-*.dll"
)
foreach ($t in $targets) {
    Get-Item $t -ErrorAction SilentlyContinue | ForEach-Object {
        Remove-Item $_.FullName -Force
        Note ('removed: ' + $_.FullName)
    }
}
# 兜底扫尾：PF 下任何残余 *.stale-* 只记录不删（人工过目）
Get-ChildItem $pf -Recurse -Filter '*.stale-*' -ErrorAction SilentlyContinue |
    ForEach-Object { Note ('leftover: ' + $_.FullName) }
Note 'done'
Get-Content $log
