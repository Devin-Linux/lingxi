# Lingxi Pinyin Green Package Installation (requires administrator: writes Program Files + registers TSF)
# No installer, no bundled third-party engines; Lingxi module + self-built frontend + engine + dictionaries
# Launcher-less: python pipe_server.py serves the IME pipe (HKCU Run autostart).
$ErrorActionPreference = 'Continue'
$src = $PSScriptRoot
$dst = Join-Path ${env:ProgramFiles(x86)} 'LingxiIME'

# 1) Stop old processes
foreach ($p in 'lingxi-server', 'ctfmon', 'TextInputHost') {
  taskkill /f /im "$p.exe" 2>$null | Out-Null
}
Get-Process python, pythonw -ErrorAction SilentlyContinue |
  Where-Object { $_.Path -like "$dst*" } | Stop-Process -Force -ErrorAction SilentlyContinue
# 2) Program files (x64/x86/python/backends)
New-Item -ItemType Directory -Force $dst | Out-Null
foreach ($item in 'backends.json', 'version.txt', 'x64', 'x86', 'python') {
  Copy-Item (Join-Path $src $item) $dst -Recurse -Force
}
# 3) Engine + system dictionary -> per-user directory (the module finds it here)
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\lingxi" | Out-Null
Copy-Item (Join-Path $src 'lingxi\*') "$env:LOCALAPPDATA\lingxi\" -Recurse -Force
# 4) Register TSF (DllRegisterServer scans input_methods and registers Lingxi via the official TSF API)
& "$env:SystemRoot\System32\regsvr32.exe" /s (Join-Path $dst 'x64\PIMETextService.dll')
& "$env:SystemRoot\SysWOW64\regsvr32.exe" /s (Join-Path $dst 'x86\PIMETextService.dll')
# 5) Launch on login (user-level) + effective immediately
$pyw = Join-Path $dst 'python\python3\pythonw.exe'
$server = Join-Path $dst 'python\input_methods\lingxi\pipe_server.py'
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'LingxiIME' -Value ('"' + $pyw + '" "' + $server + '"')
Start-Process $pyw -ArgumentList ('"' + $server + '"')
Start-Sleep -Seconds 2
taskkill /f /im ctfmon.exe 2>$null | Out-Null
Write-Output 'Lingxi Pinyin installed. Log out/in or restart apps if icons do not refresh.'
