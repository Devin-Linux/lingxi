# Remove PIME bundled engines except lingxi (user request).
# 1) unregister their LanguageProfiles (keep {7498B91F} = lingxi)
# 2) delete their module dirs (so future regsvr32 can't resurrect them)
# 3) drop their per-user language associations (zh-Hant etc.)
# 4) restart input stack
$ErrorActionPreference = 'Continue'
$log = 'C:\Users\Public\lingxi\uninstall-others.log'
Remove-Item $log -ErrorAction SilentlyContinue

$tip = 'HKLM:\SOFTWARE\Microsoft\CTF\TIP\{35F67E9D-A54D-4177-9697-8B0AB71A9E04}\LanguageProfile'
Get-ChildItem $tip -ErrorAction SilentlyContinue | ForEach-Object {
  $langKey = $_
  Get-ChildItem $langKey.PSPath -ErrorAction SilentlyContinue | ForEach-Object {
    if ($_.PSChildName -ne '{7498B91F-7703-4A63-A185-B865632C01E9}') {
      Remove-Item $_.PSPath -Recurse -Force
      Add-Content $log ('removed profile: ' + $langKey.PSChildName + '\' + $_.PSChildName)
    }
  }
}

$dst = 'C:\Program Files (x86)\PIME\python\input_methods'
Get-ChildItem $dst -Directory -ErrorAction SilentlyContinue |
  Where-Object { $_.Name -ne 'lingxi' } | ForEach-Object {
    Remove-Item $_.FullName -Recurse -Force
    Add-Content $log ('removed dir: ' + $_.Name)
  }

Get-ChildItem 'HKCU:\Control Panel\International\User Profile' -ErrorAction SilentlyContinue |
  ForEach-Object {
    $locale = $_.PSChildName
    if ($locale -ne 'zh-Hans-CN') {
      $_.Property | Where-Object { $_ -match '35F67E9D' } | ForEach-Object {
        Remove-ItemProperty -Path ('HKCU:\Control Panel\International\User Profile\' + $locale) -Name $_
        Add-Content $log ('removed assoc: ' + $locale + '\' + $_)
      }
    }
  }

taskkill /f /im TextInputHost.exe 2>$null | Out-Null
taskkill /f /im ctfmon.exe 2>$null | Out-Null
Add-Content $log 'done'
