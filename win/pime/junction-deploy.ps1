# Replace installed lingxi module dir with a junction to the repo copy (free iteration).
$ErrorActionPreference = 'Continue'
$log = 'C:\Users\Public\lingxi\junction-deploy.log'
Remove-Item $log -ErrorAction SilentlyContinue
$dst = 'C:\Program Files (x86)\PIME\python\input_methods\lingxi'
$src = 'D:\dev\lingxi\win\pime\lingxi-module'
cmd /c rd /s /q "$dst" 2>&1 | Out-String | Add-Content $log
cmd /c mklink /J "$dst" "$src" 2>&1 | Out-String | Add-Content $log
Add-Content $log ('files: ' + ((Get-ChildItem $dst -ErrorAction SilentlyContinue | Measure-Object).Count))
Add-Content $log 'done'
