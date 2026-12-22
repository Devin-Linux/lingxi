# 灵犀打字数据双机同步（Windows 侧；与 Linux 侧 scripts/sync-typing-data.sh 配对）。
#
# 同步对象 = 个人学习数据（learned.dict.yaml 选词计数），
# 不是系统词库（词库两机同源，走 git / 词库包）。落点 %LOCALAPPDATA%\lingxi\
# （lingxi-server.exe 的状态目录，与 Linux $XDG_STATE_HOME/lingxi\ 对称）。
# 历史注记：memory.jsonl（P2 用户记忆）原在同步清单里，2026-11-28 随 ⇥ 续写
# 撤除出清（FEATURES §4 A14）——其唯一 LLM 消费方就是续写 prompt。
#
# 两侧对等、无先后（2026-11-24 改）：两台机平时都在用，数据同时在变，所以没有
# 「上传/下载」，也没有哪一步用一台的数据覆盖另一台。任一机器随时跑一次同步 =
#   停服 → 把对方上次导出合并进本机（次数取较大值，幂等不翻倍，
#   本机只增不减）→ 把本机最新导出给对方 → 拉起后端。
# 先在哪台跑、各跑几次都不丢数据；两次同步之间新学的，下次同步带走。
#
# 中转目录（Samba）:
#   \\dw-PC\SSD\lingxi-sync\from-win\   本机导出（Linux 同步时读）
#   \\dw-PC\SSD\lingxi-sync\to-win\     Linux 导出（本机同步时读）
# 合并本体两侧同一个命令: lingxi-server sync-merge <对方导出目录> <本机导出目录>
#
# 注意: overrides.dict.yaml 不走本脚本——它在 git 里两机同源，Windows 机
# git pull 后把 D:\dev\lingxi\data\overrides.dict.yaml 拷到
# %LOCALAPPDATA%\lingxi\ 即生效（win-main 2026.11 起运行时解析）。
#
# 用法（管理员不需要，当前用户即可）:
#   powershell -File sync-win.ps1            # 菜单（双击 sync-win.cmd 等效）
#   powershell -File sync-win.ps1 sync       # 同步: 合并 to-win → 本机，导出 → from-win
#   powershell -File sync-win.ps1 status     # 两侧文件概况
# 自测钩子（与 Linux 侧脚本同名）: LINGXI_SYNC_HUB 换中转目录、LINGXI_SERVER_BIN
#   换 server 路径、LINGXI_SYNC_NO_STOP=1 不停服不拉起——配合 LINGXI_LEARNED_PATH
#   指向隔离副本（server 见此项即放行在线守卫）。
param([string]$Action = "menu")

$Hub = if ($env:LINGXI_SYNC_HUB) { $env:LINGXI_SYNC_HUB } else { "\\dw-PC\SSD\lingxi-sync" }  # Samba 主机名变了改这里（或设 LINGXI_SYNC_HUB）
$From  = Join-Path $Hub "from-win"     # 本机导出
$To    = Join-Path $Hub "to-win"       # Linux 导出
$State = "$env:LOCALAPPDATA\lingxi"
$Server = if ($env:LINGXI_SERVER_BIN) { $env:LINGXI_SERVER_BIN } else { Join-Path $State "lingxi-server.exe" }
$Files = "learned.dict.yaml"
$TmpDir = if ($env:TEMP) { $env:TEMP } else { $State }

function Show-Status {
    Write-Host "=== 本机（Windows）$State"
    foreach ($f in $Files) {
        $p = Join-Path $State $f
        if (Test-Path $p) {
            $lines = (Get-Content $p | Measure-Object -Line).Lines
            Write-Host ("  {0,-18} {1,6} 行  {2}" -f $f, $lines, (Get-Item $p).LastWriteTime)
        }
    }
    Write-Host "=== 中转目录 $Hub"
    if (-not (Test-Path $Hub)) { Write-Host "  连不上（Samba 主机不在线? IP 变了改脚本顶部）"; return }
    $dirs = @(@($From, "本机导出（Linux 同步时并入）"), @($To, "Linux 导出（本机同步时并入）"))
    foreach ($d in $dirs) {
        Write-Host ("--- {0}  {1}" -f $d[0], $d[1])
        $any = $false
        foreach ($f in $Files) {
            $p = Join-Path $d[0] $f
            if (Test-Path $p) {
                $lines = (Get-Content $p | Measure-Object -Line).Lines
                Write-Host ("  {0,-18} {1,6} 行  {2}" -f $f, $lines, (Get-Item $p).LastWriteTime)
                $any = $true
            }
        }
        if (-not $any) { Write-Host "  （空）" }
    }
}

function Stop-Server {
    $procs = @(Get-Process -Name "lingxi-server" -ErrorAction SilentlyContinue)
    if ($procs.Count) {
        $procs | Stop-Process -Force
        foreach ($p in $procs) { [void]$p.WaitForExit(3000) }
        Write-Host "已停后端（合并期间必须停：在线时内存计数会把合并结果覆盖写回）"
    }
}

function Find-PimePython {
    # 拉起后端用 PIME 自带 python（输入法运行时必在）：子进程继承真实文件句柄。
    # 不用 Start-Process -RedirectStandardOutput——那是本脚本在代读，脚本一退，
    # 常驻后端再写日志就阻塞。
    $run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).LingxiIME
    if ($run -and $run -match '^"([^"]+)pythonw\.exe"') {
        $py = Join-Path $Matches[1] 'python.exe'
        if (Test-Path $py) { return $py }
    }
    $py = 'C:\Program Files (x86)\PIME\python\python3\python.exe'
    if (Test-Path $py) { return $py }
    return $null
}

function Start-Server {
    # 裸起补位只为省掉首键冷启动；就算这里失败，下次输入时输入法也会自己拉起。
    $py = Find-PimePython
    if ($py) {
        $code = "import os,subprocess,sys;f=open(sys.argv[2],'ab');subprocess.Popen([sys.argv[1]],creationflags=0x08000000,env=dict(os.environ),stdin=subprocess.DEVNULL,stdout=f,stderr=subprocess.STDOUT);f.close()"
        & $py -c $code $Server (Join-Path $State 'server-live.log')
    }
    for ($i = 0; $i -lt 50; $i++) {
        try {
            $p = New-Object System.IO.Pipes.NamedPipeClientStream('.', 'lingxi', [System.IO.Pipes.PipeDirection]::InOut)
            $p.Connect(800)
            $w = New-Object System.IO.StreamWriter($p); $w.AutoFlush = $true
            $w.WriteLine('{"op":"ping"}')
            $r = New-Object System.IO.StreamReader($p)
            $ok = [bool]$r.ReadLine()
            $w.Dispose(); $r.Dispose(); $p.Dispose()
            if ($ok) { Write-Host "后端已拉起，输入法可直接用"; return }
        } catch { }
        Start-Sleep -Milliseconds 200
    }
    Write-Host "后端未在 10 秒内就绪——下次输入时输入法会自动再拉一次"
}

function Invoke-Merge {
    # 后端的中文输出是 UTF-8：落临时文件按 UTF-8 读回再显示（直接继承控制台会按
    # GBK 解成乱码）。sync-merge 是短命进程，-Wait 期间由本脚本代读无妨。
    $o = Join-Path $TmpDir "lingxi-sync-out.txt"
    $e = Join-Path $TmpDir "lingxi-sync-err.txt"
    $p = Start-Process -FilePath $Server -ArgumentList 'sync-merge', "`"$To`"", "`"$From`"" `
        -NoNewWindow -Wait -PassThru -RedirectStandardOutput $o -RedirectStandardError $e
    $lines = @()
    foreach ($f in $o, $e) {
        if (Test-Path $f) { $lines += Get-Content $f -Encoding UTF8 }
    }
    Remove-Item $o, $e -ErrorAction SilentlyContinue
    return [pscustomobject]@{ Code = $p.ExitCode; Lines = $lines }
}

function Do-Sync {
    if (-not (Test-Path $Server)) { Write-Host "找不到后端程序: $Server"; exit 1 }
    if (-not (Test-Path $Hub)) { Write-Host "中转目录连不上: $Hub（Samba 主机不在线? IP 变了改脚本顶部）"; exit 1 }
    $noStop = ($env:LINGXI_SYNC_NO_STOP -eq "1")
    if (-not $noStop) { Stop-Server }
    $r = Invoke-Merge
    $r.Lines | ForEach-Object { Write-Host "  $_" }
    if ($r.Code -ne 0) {
        Write-Host "同步失败，上面是后端的报错。"
        if (-not $noStop) { Start-Server }
        exit 1
    }
    if (-not $noStop) { Start-Server }
    Write-Host "同步完成：Linux 那边下次跑 lingxi-sync 就会并入本机最新数据。"
}

function Show-Menu {
    while ($true) {
        Write-Host ""
        Write-Host "===== 灵犀打字数据同步（Windows 侧）====="
        Write-Host " 本机数据: $State"
        Write-Host " 中转目录: $Hub"
        Write-Host "  [1] 同步（并入 Linux 的最新导出，并把本机最新导出给它；两台哪台先跑都行）"
        Write-Host "  [2] 查看两侧文件概况"
        Write-Host "  [0] 退出"
        $sel = Read-Host "选择"
        switch ($sel) {
            "1" { Do-Sync }
            "2" { Show-Status }
            "0" { return }
        }
    }
}

switch ($Action) {
    "sync"   { Do-Sync }
    "status" { Show-Status }
    menu     { Show-Menu }
    default  { Write-Host "用法: sync-win.ps1 [menu|sync|status]"; exit 2 }
}
