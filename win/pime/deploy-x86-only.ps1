# One-off: x86 DLL rename-copy into PF (elevated; pair with deploy-elevated.ps1
# whose plain x86 copy silently failed on a mapped image, 2026-11-06).
$ErrorActionPreference = 'Stop'
$pf = 'C:\Program Files (x86)\PIME'
$log = 'C:\Users\Public\lingxi\deploy-elevated.log'
$stale = 'PIMETextService.stale-x86-{0}.dll' -f (Get-Date -Format 'HHmmss')
Rename-Item "$pf\x86\PIMETextService.dll" $stale -Force
Copy-Item 'D:\dev\lingxi\win\pime-src\build32\PIMETextService\Release\PIMETextService.dll' "$pf\x86\" -Force
Add-Content $log ("x86 redeployed size=" + (Get-Item "$pf\x86\PIMETextService.dll").Length + " stale=$stale")
