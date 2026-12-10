# Launcher-less era elevated PF deploy (single UAC):
#   0. Recycle previous-generation .stale DLLs (rollback = latest generation only)
#   1. PF x64 DLL rename-copy (live image can be renamed, not overwritten)
#   2. PF x86 DLL rename-copy (mapped 32-bit image refuses write-open too --
#      plain Copy-Item silently failed 2026-11-06, leaving stock 2023 file)
$ErrorActionPreference = 'Continue'
$pf = 'C:\Program Files (x86)\PIME'
$log = 'C:\Users\Public\lingxi\deploy-elevated.log'
Remove-Item $log -ErrorAction SilentlyContinue
function Note($m) { Add-Content $log $m }

# 0) recycle previous-generation stale (exactly one rollback generation kept)
Get-Item "$pf\x64\PIMETextService.stale-*.dll", "$pf\x86\PIMETextService.stale-*.dll" -ErrorAction SilentlyContinue |
    ForEach-Object { Remove-Item $_.FullName -Force; Note ("stale recycled: " + $_.Name) }

# 1) x64 DLL rename-copy
$staleDll = 'PIMETextService.stale-{0}.dll' -f (Get-Date -Format 'HHmmss')
Rename-Item "$pf\x64\PIMETextService.dll" $staleDll -Force
if (Test-Path "$pf\x64\PIMETextService.dll") { Note 'FATAL: x64 rename failed'; exit 1 }
Copy-Item 'D:\dev\lingxi\win\pime-src\build64\PIMETextService\Release\PIMETextService.dll' "$pf\x64\" -Force
Note ("x64 deployed size=" + (Get-Item "$pf\x64\PIMETextService.dll").Length + " stale=$staleDll")

# 2) x86 DLL rename-copy (mapped 32-bit images refuse write-open too --
#    2026-11-06: plain Copy-Item silently failed, leaving stock 2023 file)
$staleDll86 = 'PIMETextService.stale-{0}.dll' -f (Get-Date -Format 'HHmmss')
Rename-Item "$pf\x86\PIMETextService.dll" $staleDll86 -Force
if (Test-Path "$pf\x86\PIMETextService.dll") { Note 'FATAL: x86 rename failed'; exit 1 }
Copy-Item 'D:\dev\lingxi\win\pime-src\build32\PIMETextService\Release\PIMETextService.dll' "$pf\x86\" -Force
Note ("x86 deployed size=" + (Get-Item "$pf\x86\PIMETextService.dll").Length + " stale=$staleDll86")

Note 'done'
