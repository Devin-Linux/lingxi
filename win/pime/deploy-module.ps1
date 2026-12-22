# Deploy lingxi module into installed PIME + re-register TIPs (elevated).
# 定位：首次装机用（copy + regsvr32 + 重启输入栈）。junction 已就位的机器
# 勿跑——步骤 2 有守卫拦下，模块日常更新走 junction 工作树（改源即生效，
# 杀 pythonw 后 PIME 按需拉起新进程）。
# Steps: locate PIME dir -> copy module -> regsvr32 each arch -> restart input stack
$ErrorActionPreference = 'Continue'
$log = 'C:\Users\Public\lingxi\deploy-module.log'
Remove-Item $log -ErrorAction SilentlyContinue

# 1) locate PIME install dir
$inst = $null
foreach ($p in 'C:\Program Files (x86)\PIME', 'C:\Program Files\PIME') {
  if (Test-Path (Join-Path $p 'python\input_methods')) { $inst = $p; break }
}
if (-not $inst) {
  $rp = Get-ItemProperty 'HKLM:\Software\PIME' -ErrorAction SilentlyContinue
  if ($rp) { $inst = $rp.InstallDir }
}
if (-not $inst) { Add-Content $log 'FATAL: PIME install dir not found'; exit 1 }
Add-Content $log ("install dir: " + $inst)

# 2) copy lingxi module
$dst = Join-Path $inst 'python\input_methods\lingxi'
# junction 守卫（2026-12-07）：已装机器上 $dst 常是 junction-deploy.ps1 建的
# 指向 D:\dev\lingxi\win\pime\lingxi-module 的 junction——对 junction
# Copy-Item -Recurse = 目录自我拷贝，破坏免提权迭代布局。 fresh 机器无
# junction，照常走拷贝。
$dstItem = Get-Item $dst -ErrorAction SilentlyContinue
if ($dstItem -and ($dstItem.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
  Add-Content $log ("FATAL: " + $dst + " is a junction; use junction-deploy.ps1 / edit source in place, aborting")
  exit 1
}
Copy-Item 'D:\dev\lingxi\win\pime\lingxi-module' $dst -Recurse -Force
Add-Content $log ("module copied: " + $dst + " files=" + (Get-ChildItem $dst | Measure-Object).Count)

# 3) re-register text services (per-arch regsvr32)
$dlls = Get-ChildItem $inst -Recurse -Filter 'PIMETextService.dll' | ForEach-Object { $_.FullName }
foreach ($dll in $dlls) {
  $arch = if ($dll -like '*x86*') { "$env:SystemRoot\SysWOW64\regsvr32.exe" } else { "$env:SystemRoot\System32\regsvr32.exe" }
  $r = & $arch /s $dll 2>&1
  Add-Content $log ("regsvr32 " + $dll + " -> " + $LASTEXITCODE + " " + $r)
}

# 4) unregister the old hand-rolled TIP (avoid two identical entries in switcher)
reg delete 'HKLM\SOFTWARE\Microsoft\CTF\TIP\{0004A1D8-D7FC-44BD-98FC-DAD2FC8053CA}' /f 2>&1 | Out-String | Add-Content $log
reg delete 'HKLM\Software\Classes\CLSID\{0004A1D8-D7FC-44BD-98FC-DAD2FC8053CA}' /f 2>&1 | Out-String | Add-Content $log
reg delete 'HKCU\Software\Classes\CLSID\{0004A1D8-D7FC-44BD-98FC-DAD2FC8053CA}' /f 2>&1 | Out-String | Add-Content $log
reg delete 'HKCU\Control Panel\International\User Profile\zh-Hans-CN' /v '0804:{0004A1D8-D7FC-44BD-98FC-DAD2FC8053CA}{E1CCB4F1-BA2B-4CF5-B998-E9685F8F682D}' /f 2>&1 | Out-String | Add-Content $log

# 5) restart input stack so CTF re-enumerates TIPs
taskkill /f /im TextInputHost.exe 2>$null | Out-Null
taskkill /f /im ctfmon.exe 2>$null | Out-Null
Add-Content $log 'done'
