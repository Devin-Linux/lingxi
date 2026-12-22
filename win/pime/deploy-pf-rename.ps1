# Replace PF x64 PIMETextService.dll via rename-replace:
# mapped images refuse write-open (Copy-Item fails silently) but CAN be
# renamed, so rename the live file away first, then copy the new build in.
# Holders keep the old image until they respawn; kill the quick-respawners
# (SearchHost / msedgewebview2) afterwards so they reload the new file.
$ErrorActionPreference = 'Continue'
$dst = 'C:\Program Files (x86)\PIME\x64\PIMETextService.dll'
$src = 'D:\dev\lingxi\win\pime-src\build64\PIMETextService\Release\PIMETextService.dll'
$log = 'C:\Users\Public\lingxi\deploy-pf-rename.log'
Remove-Item $log -ErrorAction SilentlyContinue
$stale = 'PIMETextService.stale-{0}.dll' -f (Get-Date -Format 'HHmmss')
Rename-Item $dst $stale -Force
if (Test-Path $dst) { Add-Content $log 'FATAL: rename failed, dst still present'; exit 1 }
Copy-Item $src $dst -Force
Add-Content $log ('deployed: size=' + (Get-Item $dst).Length + ' stale=' + $stale)
Add-Content $log 'done'
taskkill /f /im SearchHost.exe 2>$null | Out-Null
taskkill /f /im msedgewebview2.exe 2>$null | Out-Null
taskkill /f /im TextInputHost.exe 2>$null | Out-Null
taskkill /f /im ctfmon.exe 2>$null | Out-Null
taskkill /f /im lingxi-server.exe 2>$null | Out-Null
Get-Process python, pythonw -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -like '*PIME*' } | Stop-Process -Force
