# Assemble the Lingxi Pinyin green deployment package (no admin needed):
# Self-built frontend DLL (DPI patch, Lingxi pipe) + embedded python runtime +
# Lingxi module + engine + system dictionaries. Launcher-less: the python
# pipe_server.py serves the IME pipe directly (HKCU Run autostart).
# Output: win/dist/lingxi-green-<ver>/ and a zip of the same name.
$ErrorActionPreference = 'Stop'
$ver = '0.4.0'
$dist = 'D:\dev\lingxi\win\dist'
$stage = Join-Path $dist "lingxi-green-$ver"
$pime = 'C:\Program Files (x86)\PIME'
$repo = 'D:\dev\lingxi'

Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$stage\x64" | Out-Null
New-Item -ItemType Directory -Force "$stage\x86" | Out-Null
New-Item -ItemType Directory -Force "$stage\lingxi" | Out-Null

# 1) Self-built DLLs from source (Lingxi pipe name patch), both archs
Copy-Item "$repo\win\pime-src\build64\PIMETextService\Release\PIMETextService.dll" "$stage\x64\"
Copy-Item "$repo\win\pime-src\build32\PIMETextService\Release\PIMETextService.dll" "$stage\x86\"
Copy-Item "$pime\backends.json" "$stage\"

# 3) python backend tree (embedded runtime + server scripts + Lingxi module only)
Copy-Item "$pime\python" "$stage\python" -Recurse
# junctions can't go into the package: first remove the junction then copy the physical files
Remove-Item "$stage\python\input_methods\lingxi" -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item "$repo\win\pime\lingxi-module" "$stage\python\input_methods\lingxi" -Recurse
Get-ChildItem "$stage\python\input_methods" -Directory |
  Where-Object { $_.Name -ne 'lingxi' } | Remove-Item -Recurse -Force
Remove-Item "$stage\python\input_methods\lingxi\__pycache__" -Recurse -Force -ErrorAction SilentlyContinue

# 4) Engine + system dictionaries
Copy-Item "$env:LOCALAPPDATA\lingxi\lingxi-server.exe" "$stage\lingxi\"
Copy-Item "$env:LOCALAPPDATA\lingxi\cn_dicts" "$stage\lingxi\cn_dicts" -Recurse

# 5) Install/uninstall scripts + version
Copy-Item "$repo\win\pime\green\install.ps1" "$stage\"
Copy-Item "$repo\win\pime\green\uninstall.ps1" "$stage\"
Set-Content (Join-Path $stage 'version.txt') $ver -Encoding UTF8

# 6) Package
Compress-Archive -Path $stage -DestinationPath (Join-Path $dist "lingxi-green-$ver.zip") -Force
Get-ChildItem $dist | Select-Object Name, Length | Format-Table
Get-ChildItem $stage | Select-Object Name | Format-Table
