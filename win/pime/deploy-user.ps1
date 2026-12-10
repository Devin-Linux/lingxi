# Launcher-less era non-elevated deploy finisher (pairs with deploy-elevated.ps1):
#   1. Public shadow DLL rename-copy (HKCU CLSID points here; loaded images can
#      be renamed away, not overwritten; Public dir is user-writable)
#   2. HKCU Run 'LingxiIME' -> pythonw.exe + pipe_server.py (only autostart)
#   3. Kill the old chain: PIME python + lingxi-server
#   4. Start the new pipe server via the Run key target
# NOTE: already-running apps keep the OLD DLL (old pipe name) until restarted.
$ErrorActionPreference = 'Continue'
$log = 'C:\Users\Public\lingxi\deploy-user.log'
Remove-Item $log -ErrorAction SilentlyContinue
function Note($m) { Add-Content $log $m }

# 0) recycle previous-generation .old DLL (rollback = latest generation only)
Get-Item 'C:\Users\Public\lingxi\PIMETextService.old-*.dll' -ErrorAction SilentlyContinue |
    ForEach-Object { Remove-Item $_.FullName -Force; Note ("old recycled: " + $_.Name) }

# 1) Public shadow DLL
$dst = 'C:\Users\Public\lingxi\PIMETextService.dll'
$src = 'D:\dev\lingxi\win\pime-src\build64\PIMETextService\Release\PIMETextService.dll'
if (Test-Path $dst) {
    $old = 'PIMETextService.old-{0}.dll' -f (Get-Date -Format 'HHmmss')
    Rename-Item $dst $old -Force
    Note ("shadow renamed to $old")
}
Copy-Item $src $dst -Force
Note ("shadow deployed size=" + (Get-Item $dst).Length)

# 2) HKCU Run key -> pythonw + pipe_server
$pyw = 'C:\Program Files (x86)\PIME\python\python3\pythonw.exe'
$server = 'C:\Program Files (x86)\PIME\python\input_methods\lingxi\pipe_server.py'
if (-not (Test-Path $pyw)) { Note 'FATAL: pythonw not found'; exit 1 }
$runVal = '"' + $pyw + '" "' + $server + '"'
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'LingxiIME' -Value $runVal
Note ("run key set: " + $runVal)

# 3) kill old chain
taskkill /f /im lingxi-server.exe 2>$null | Out-Null
Get-Process python, pythonw -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -like '*PIME*' } | Stop-Process -Force -ErrorAction SilentlyContinue
Note 'old chain killed'

# 4) start new pipe server (cmd start mangles quoted paths -- parse + native start)
if ($runVal -match '^"([^"]+)"\s*"?(.*?)"?$') {
    Start-Process -FilePath $Matches[1] -ArgumentList ('"' + $Matches[2] + '"')
} else {
    Note ('FATAL: unparseable run value: ' + $runVal)
    exit 1
}
Start-Sleep -Seconds 2
Get-Process pythonw, python -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -like '*PIME*' } |
    ForEach-Object { Note ("running: pid=" + $_.Id + " " + $_.Path) }

# 5) bounce quick-respawners so they reload the NEW DLL (old in-memory images
#    still dial the dead Launcher pipe). ctfmon kill resets IME choice to
#    MS Pinyin -- Win+Space back to Lingxi (known false fault, see WINDOWS.md).
Start-Sleep -Seconds 2
taskkill /f /im ctfmon.exe 2>$null | Out-Null
taskkill /f /im TextInputHost.exe 2>$null | Out-Null
taskkill /f /im SearchHost.exe 2>$null | Out-Null
taskkill /f /im msedgewebview2.exe 2>$null | Out-Null
Note 'quick-respawners bounced'
Note 'done'
Get-Content $log
