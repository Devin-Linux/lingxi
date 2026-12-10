# Restart the lingxi IME backend chain (non-elevated, launcher-less era).
# Kills the python pipe server (PIME tree) + lingxi-server engine, then starts
# whatever the HKCU Run 'LingxiIME' value points at (pythonw.exe pipe_server.py).
# The IME dead until a client types? No: Run-key target is the permanent
# resident; DLL reconnects lazily on next keystroke.
$ErrorActionPreference = 'Continue'
taskkill /f /im lingxi-server.exe 2>$null | Out-Null
$py = Get-Process python, pythonw -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -like '*PIME*' }
$py | Stop-Process -Force -ErrorAction SilentlyContinue
Write-Output ('killed: ' + (($py.Id) -join ','))
$run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).LingxiIME
if (-not $run) { Write-Output 'FATAL: HKCU Run LingxiIME not set'; exit 1 }
Write-Output ("starting: " + $run)
# cmd start mangles quoted paths -- parse exe/args and start natively
if ($run -match '^"([^"]+)"\s*"?(.*?)"?$') {
    Start-Process -FilePath $Matches[1] -ArgumentList ('"' + $Matches[2] + '"')
} else {
    Write-Output 'FATAL: unparseable run value'
    exit 1
}
Start-Sleep -Seconds 2
Get-Process pythonw, python -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -like '*PIME*' } |
    ForEach-Object { Write-Output ("running: pid=" + $_.Id) }
