# Lingxi Pinyin Green Package Uninstall (requires administrator)
$ErrorActionPreference = 'Continue'
$dst = Join-Path ${env:ProgramFiles(x86)} 'LingxiIME'
taskkill /f /im lingxi-server.exe 2>$null | Out-Null
Get-Process python, pythonw -ErrorAction SilentlyContinue |
  Where-Object { $_.Path -like "$dst*" } | Stop-Process -Force -ErrorAction SilentlyContinue
& "$env:SystemRoot\System32\regsvr32.exe" /u /s (Join-Path $dst 'x64\PIMETextService.dll')
& "$env:SystemRoot\SysWOW64\regsvr32.exe" /u /s (Join-Path $dst 'x86\PIMETextService.dll')
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'LingxiIME' -ErrorAction SilentlyContinue
Remove-Item $dst -Recurse -Force
taskkill /f /im ctfmon.exe 2>$null | Out-Null
Write-Output 'Uninstalled. User data kept in %LOCALAPPDATA%\lingxi (delete manually if unwanted).'
