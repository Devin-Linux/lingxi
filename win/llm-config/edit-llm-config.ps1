# lingxi LLM 平台配置编辑器（FEATURES A4 配套工具；2026-11-05 自动保存修订）
# 用途：编辑 %APPDATA%\lingxi\llm.json —— 云端平台（有序，行序=故障转移顺序，
#       本地退路固定最后）的 Base URL / API 格式 / API KEY / 模型 / 超时 / 扩展参数。
# 保存语义：**改动即存**——单元格编辑结束/勾选切换/本地字段失焦/换行换序/关窗
#       时都自动写盘，无"保存"按钮；底部状态栏显示最近保存时刻。
# 用法：edit-llm-config.ps1              打开图形界面
#       edit-llm-config.ps1 -SelfTest    无 UI 自检（模板加载 + 保存回读）
#       edit-llm-config.ps1 -TestLocal   无 UI 测本地退路连通性
#       edit-llm-config.ps1 -AutoSaveTest 无 UI 验证自动保存真路径（建窗→改值→存→回读断言）
# 文件缺失时自动从脚本同目录 llm.json 模板初始化。
param([switch]$SelfTest, [switch]$TestLocal, [switch]$AutoSaveTest)

$ErrorActionPreference = "Stop"
$Script:ConfigPath = Join-Path $env:APPDATA "lingxi\llm.json"
$TemplatePath = Join-Path $PSScriptRoot "llm.json"

function ConvertTo-HashtableDeep($obj) {
    # PSCustomObject -> hashtable（递归），便于序列化控制
    if ($obj -is [System.Collections.IDictionary]) {
        $h = @{}
        foreach ($k in $obj.Keys) { $h[$k] = ConvertTo-HashtableDeep $obj[$k] }
        return $h
    }
    if ($obj -is [PSCustomObject]) {
        $h = @{}
        foreach ($p in $obj.PSObject.Properties) { $h[$p.Name] = ConvertTo-HashtableDeep $p.Value }
        return $h
    }
    if ($obj -is [System.Collections.IEnumerable] -and $obj -isnot [string]) {
        $list = @()
        foreach ($item in $obj) { $list += ,(ConvertTo-HashtableDeep $item) }
        return ,$list
    }
    return $obj
}

function New-DefaultProvider([string]$name) {
    @{ enabled = $true; name = $name; base_url = ""; api_format = "openai";
       api_key = ""; model = ""; timeout_ms = 6000; extra = @{} }
}

function Read-Config {
    if (-not (Test-Path $Script:ConfigPath)) {
        if (Test-Path $TemplatePath) {
            $dir = Split-Path $Script:ConfigPath
            if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
            Copy-Item $TemplatePath $Script:ConfigPath
        }
    }
    if (Test-Path $Script:ConfigPath) {
        $raw = [System.IO.File]::ReadAllText($Script:ConfigPath)
        $v = ConvertFrom-Json $raw
        $cfg = ConvertTo-HashtableDeep $v
    } else {
        $cfg = @{ v = 1; providers = @(); local = New-DefaultProvider "本地退路" }
        $cfg.local.base_url = "http://127.0.0.1:8080"
        $cfg.local.timeout_ms = 2000
    }
    if (-not $cfg.providers) { $cfg.providers = @() }
    # 补齐缺省字段（旧版本文件兼容）
    foreach ($p in $cfg.providers) {
        foreach ($k in @("enabled","name","base_url","api_format","api_key","model","timeout_ms","extra")) {
            if (-not $p.ContainsKey($k)) {
                switch ($k) {
                    "enabled" { $p[$k] = $true }
                    "timeout_ms" { $p[$k] = 6000 }
                    "extra" { $p[$k] = @{} }
                    "api_format" { $p[$k] = "openai" }
                    default { $p[$k] = "" }
                }
            }
        }
    }
    if (-not $cfg.local) { $cfg.local = New-DefaultProvider "本地退路" }
    if (-not $cfg.local.ContainsKey("timeout_ms")) { $cfg.local.timeout_ms = 2000 }
    if (-not $cfg.local.ContainsKey("extra")) { $cfg.local.extra = @{} }
    return ,$cfg
}

function Save-Config($cfg) {
    $dir = Split-Path $Script:ConfigPath
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    # 写前备份（2026-11-05：本编辑器旧内存态曾覆盖外部写入的 extra——加 .bak 兜底）
    if (Test-Path $Script:ConfigPath) {
        Copy-Item $Script:ConfigPath "$Script:ConfigPath.bak" -Force
    }
    # 无 BOM UTF-8（serde_json 不收 BOM）
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($Script:ConfigPath, ($cfg | ConvertTo-Json -Depth 8), $utf8NoBom)
    $Script:LoadedMtime = [DateTime]::MinValue
    if (Test-Path $Script:ConfigPath) {
        $Script:LoadedMtime = (Get-Item $Script:ConfigPath).LastWriteTimeUtc
    }
}

function Test-Endpoint([hashtable]$p) {
    # 用 HttpWebRequest 手工解码（PS5.1 Invoke-RestMethod 对无 charset 响应按 Latin-1 解，中文会乱）
    $base = ("{0}" -f $p.base_url).Trim().TrimEnd('/')
    if ($base -eq "") { return @{ ok = $false; msg = "Base URL 为空" } }
    $uri = "$base/chat/completions"
    $body = @{ messages = ,@{ role = "user"; content = "1+1=?只回答数字" }; max_tokens = 16;
               chat_template_kwargs = @{ enable_thinking = $false } }
    if ($p.model -ne "") { $body.model = $p.model }
    if ($p.extra -and $p.extra.Count -gt 0) {
        foreach ($k in $p.extra.Keys) { $body[$k] = $p.extra[$k] }
    }
    $json = ConvertTo-Json $body -Depth 8
    try {
        $req = [System.Net.HttpWebRequest]::Create($uri)
        $req.Method = "POST"
        $req.ContentType = "application/json"
        $req.Timeout = 20000
        $req.ReadWriteTimeout = 20000
        if ($p.api_key -ne "") { $req.Headers.Add("Authorization", "Bearer " + $p.api_key) }
        $bytes = [System.Text.Encoding]::UTF8.GetBytes($json)
        $rs = $req.GetRequestStream()
        $rs.Write($bytes, 0, $bytes.Length)
        $rs.Close()
        $resp = $req.GetResponse()
        $rstream = $resp.GetResponseStream()
        $ms = New-Object System.IO.MemoryStream
        $rstream.CopyTo($ms)
        $text = [System.Text.Encoding]::UTF8.GetString($ms.ToArray())
        $rstream.Close(); $resp.Close()
        $j = ConvertFrom-Json $text
        $content = $j.choices[0].message.content
        if ($null -eq $content) { $content = ($text.Substring(0, [Math]::Min(120, $text.Length))) }
        return @{ ok = $true; msg = ($content -replace "`r", "" -replace "`n", " ⏎ ") }
    } catch {
        $msg = $_.Exception.Message
        try {
            $web = $_.Exception.InnerException
            if ($web -and $web.Response) {
                $er = $web.Response.GetResponseStream()
                $ms2 = New-Object System.IO.MemoryStream
                $er.CopyTo($ms2)
                $etext = [System.Text.Encoding]::UTF8.GetString($ms2.ToArray())
                if ($etext.Length -gt 0) { $msg = ($etext.Substring(0, [Math]::Min(200, $etext.Length))) }
            }
        } catch { }
        return @{ ok = $false; msg = $msg }
    }
}

if ($TestLocal) {
    $cfg = Read-Config
    $res = Test-Endpoint $cfg.local
    if ($res.ok) { Write-Host "TestLocal: PASS —— $($res.msg)"; exit 0 }
    Write-Host "TestLocal: FAIL —— $($res.msg)"; exit 1
}

if ($SelfTest) {
    $cfg = Read-Config
    Write-Host ("providers: " + $cfg.providers.Count)
    foreach ($p in $cfg.providers) { Write-Host ("  - {0}  {1}  {2}" -f $p.name, $p.base_url, $p.model) }
    Write-Host ("local: " + $cfg.local.base_url + " (timeout " + $cfg.local.timeout_ms + "ms)")
    $tmp = $env:TEMP + "\lingxi-llm-selftest.json"
    $Script:ConfigPath = $tmp
    Save-Config $cfg
    $back = Read-Config
    $ok = ($back.providers.Count -eq $cfg.providers.Count) -and ($back.local.base_url -eq $cfg.local.base_url)
    Remove-Item $tmp -Force
    if ($ok) { Write-Host "SelfTest: PASS（模板加载 + 保存回读一致）"; exit 0 }
    Write-Host "SelfTest: FAIL"; exit 1
}

# ---------------- GUI ----------------
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()

$cfg = Read-Config
# 未知键保活：加载态快照（2026-11-05 起模板含 base_url_anthropic / voice 段等
# 编辑器尚无 UI 的字段——保存时必须原样带回，否则一次保存就抹掉）
$Script:LoadedProviders = $cfg.providers
$Script:LoadedLocal = $cfg.local
$Script:LoadedExtra = @{}
foreach ($k in $cfg.Keys) { if (@("v","providers","local") -notcontains $k) { $Script:LoadedExtra[$k] = $cfg[$k] } }
# 外部修改检测基线（2026-11-05：旧内存态无条件覆盖曾抹掉外部写入的 extra）
$Script:LoadedMtime = [DateTime]::MinValue
if (Test-Path $Script:ConfigPath) {
    $Script:LoadedMtime = (Get-Item $Script:ConfigPath).LastWriteTimeUtc
}

$form = New-Object System.Windows.Forms.Form
$form.Text = "灵犀 LLM 平台配置（行序 = 故障转移顺序；改动即自动保存）"
$form.Size = New-Object System.Drawing.Size(980, 640)
$form.StartPosition = "CenterScreen"
$form.Font = New-Object System.Drawing.Font("Microsoft YaHei UI", 9)
$form.FormBorderStyle = "FixedDialog"
$form.MaximizeBox = $false

$grid = New-Object System.Windows.Forms.DataGridView
$grid.Location = New-Object System.Drawing.Point(10, 10)
$grid.Size = New-Object System.Drawing.Size(944, 360)
$grid.AllowUserToAddRows = $false
$grid.AllowUserToDeleteRows = $false
$grid.RowHeadersVisible = $false
$grid.AutoSizeColumnsMode = "Fill"
$grid.SelectionMode = "CellSelect"
$grid.MultiSelect = $false
$grid.EditMode = "EditOnKeystrokeOrF2"

$colEnabled = New-Object System.Windows.Forms.DataGridViewCheckBoxColumn
$colEnabled.Name = "enabled"; $colEnabled.HeaderText = "启用"; $colEnabled.Width = 44; $colEnabled.AutoSizeMode = "None"
$colName = New-Object System.Windows.Forms.DataGridViewTextBoxColumn
$colName.Name = "name"; $colName.HeaderText = "名称"
$colUrl = New-Object System.Windows.Forms.DataGridViewTextBoxColumn
$colUrl.Name = "base_url"; $colUrl.HeaderText = "Base URL（含版本段）"
$colFmt = New-Object System.Windows.Forms.DataGridViewComboBoxColumn
$colFmt.Name = "api_format"; $colFmt.HeaderText = "API 格式"
[void]$colFmt.Items.Add("openai")
[void]$colFmt.Items.Add("anthropic")
$colFmt.FlatStyle = "Flat"
$colKey = New-Object System.Windows.Forms.DataGridViewTextBoxColumn
$colKey.Name = "api_key"; $colKey.HeaderText = "API KEY"
$colModel = New-Object System.Windows.Forms.DataGridViewTextBoxColumn
$colModel.Name = "model"; $colModel.HeaderText = "模型"
$colTimeout = New-Object System.Windows.Forms.DataGridViewTextBoxColumn
$colTimeout.Name = "timeout_ms"; $colTimeout.HeaderText = "超时ms"
$colExtra = New-Object System.Windows.Forms.DataGridViewTextBoxColumn
$colExtra.Name = "extra"; $colExtra.HeaderText = "扩展参数(JSON)"

foreach ($c in @($colEnabled, $colName, $colUrl, $colFmt, $colKey, $colModel, $colTimeout, $colExtra)) { [void]$grid.Columns.Add($c) }

foreach ($p in $cfg.providers) {
    $extraText = if ($p.extra -and $p.extra.Count -gt 0) { $p.extra | ConvertTo-Json -Depth 4 -Compress } else { "" }
    $idx = $grid.Rows.Add($p.enabled -eq $true, $p.name, $p.base_url, $p.api_format, $p.api_key, $p.model, $p.timeout_ms, $extraText)
    $grid.Rows[$idx].Cells["api_format"].Value = $p.api_format
}

# ---- 自动保存核心 ----
$status = New-Object System.Windows.Forms.Label
$status.AutoSize = $false
$status.Location = New-Object System.Drawing.Point(10, 608)
$status.Size = New-Object System.Drawing.Size(944, 22)
$status.ForeColor = [System.Drawing.Color]::Gray
$status.Text = "自动保存已开启（改动即存）　配置文件: $Script:ConfigPath"

function Save-UiConfig {
    # 从 UI 收集 → 写盘 → 状态栏反馈；全程无模态弹窗
    try {
        # 外部修改检测：文件在加载后被别的窗口/工具改过 → 拒绝覆盖（旧内存态
        # 会抹掉外部写入，2026-11-05 实证）；只拦"晚于基线 2s"的外部写入——
        # NTFS 时间戳惰性刷新会让刚写文件的即时重读有毫秒级偏差，等值比较
        # 会误伤自己（AutoSaveTest 实证），故用容差
        if ((Test-Path $Script:ConfigPath) -and $Script:LoadedMtime -ne [DateTime]::MinValue) {
            $now = (Get-Item $Script:ConfigPath).LastWriteTimeUtc
            if ($now -gt $Script:LoadedMtime.AddSeconds(2)) {
                $status.ForeColor = [System.Drawing.Color]::Firebrick
                $status.Text = "配置文件在外部被修改，已放弃本次覆盖（请关闭编辑器重新打开以加载新值）"
                return $false
            }
        }
        if ($grid.CurrentCell -ne $null) { $grid.EndEdit() }
        $providers = @()
        for ($i = 0; $i -lt $grid.RowCount; $i++) {
            $row = $grid.Rows[$i]
            $en = $false
            try {
                $v = $row.Cells["enabled"].Value
                $en = ($v -eq $true) -or ($v -eq "True") -or ($v -eq "true")
            } catch { }
            $extraH = @{}
            $extraRaw = [string]$row.Cells["extra"].Value
            if ($extraRaw.Trim() -ne "") {
                try { $extraH = ConvertTo-HashtableDeep (ConvertFrom-Json $extraRaw) } catch { $extraH = @{} }
            }
            $timeout = 6000L
            try { $timeout = [long][string]$row.Cells["timeout_ms"].Value } catch { }
            if ($timeout -le 0) { $timeout = 6000L }
            $fmt = [string]$row.Cells["api_format"].Value
            if (@("openai","anthropic") -notcontains $fmt) { $fmt = "openai" }
            # 以加载态为底，仅覆盖编辑器有 UI 的已知键（base_url_anthropic 等未知键保活）
            $rowOut = @{}
            if ($i -lt $Script:LoadedProviders.Count -and $Script:LoadedProviders[$i] -is [System.Collections.IDictionary]) {
                foreach ($k in $Script:LoadedProviders[$i].Keys) { $rowOut[$k] = $Script:LoadedProviders[$i][$k] }
            }
            $rowOut.enabled = $en
            $rowOut.name = [string]$row.Cells["name"].Value
            $rowOut.base_url = ([string]$row.Cells["base_url"].Value).Trim()
            $rowOut.api_format = $fmt
            $rowOut.api_key = [string]$row.Cells["api_key"].Value
            $rowOut.model = [string]$row.Cells["model"].Value
            $rowOut.timeout_ms = $timeout
            $rowOut.extra = $extraH
            $providers += $rowOut
        }
        $ltimeout = 2000L
        try { $ltimeout = [long]$pairTimeout[1].Text } catch { }
        if ($ltimeout -le 0) { $ltimeout = 2000L }
        # local 同样以加载态为底保活未知键
        $localOut = @{}
        if ($Script:LoadedLocal -is [System.Collections.IDictionary]) {
            foreach ($k in $Script:LoadedLocal.Keys) { $localOut[$k] = $Script:LoadedLocal[$k] }
        }
        $localOut.enabled = $localEnabled.Checked
        $localOut.name = "本地退路"
        $localOut.base_url = $pairUrl[1].Text.Trim()
        $localOut.api_format = $pairFmt[1].Text
        $localOut.api_key = $pairKey[1].Text
        $localOut.model = $pairModel[1].Text
        $localOut.timeout_ms = $ltimeout
        $localOut.extra = @{}
        $cfgOut = @{ v = 1; providers = $providers; local = $localOut }
        # 顶层未知键（voice 段等）原样带回
        foreach ($k in $Script:LoadedExtra.Keys) { $cfgOut[$k] = $Script:LoadedExtra[$k] }
        Save-Config $cfgOut
        $status.ForeColor = [System.Drawing.Color]::Gray
        $status.Text = ("已自动保存 {0}　配置文件: {1}" -f (Get-Date -Format "HH:mm:ss"), $Script:ConfigPath)
        return $true
    } catch {
        $status.ForeColor = [System.Drawing.Color]::Firebrick
        $status.Text = ("自动保存失败: {0}" -f $_.Exception.Message)
        return $false
    }
}

# 触发点：单元格编辑结束 / 勾选即提交即存 / 换序 / 本地字段失焦 / 关窗
$grid.Add_CellEndEdit({ Save-UiConfig | Out-Null })
$grid.Add_CurrentCellDirtyStateChanged({
    # 复选框/下拉不等人：脏了立即提交（提交会引发 CellValueChanged→保存）
    if ($grid.IsCurrentCellDirty) { $grid.CommitEdit([System.Windows.Forms.DataGridViewDataErrorContexts]::Commit) }
})
$grid.Add_CellValueChanged({ Save-UiConfig | Out-Null })
$form.Add_FormClosing({ if ($grid.CurrentCell -ne $null) { $grid.EndEdit() }; Save-UiConfig | Out-Null })

function Swap-Rows($a, $b) {
    if ($a -lt 0 -or $b -lt 0 -or $a -ge $grid.RowCount -or $b -ge $grid.RowCount -or $a -eq $b) { return }
    $vals = @{}
    foreach ($c in $grid.Columns) { $vals[$c.Name] = $grid.Rows[$a].Cells[$c.Name].Value }
    foreach ($c in $grid.Columns) { $grid.Rows[$a].Cells[$c.Name].Value = $grid.Rows[$b].Cells[$c.Name].Value }
    foreach ($c in $grid.Columns) { $grid.Rows[$b].Cells[$c.Name].Value = $vals[$c.Name] }
    $grid.CurrentCell = $grid.Rows[$b].Cells[1]
    Save-UiConfig | Out-Null
}

# ---- 按钮行 ----
$btnPanel = New-Object System.Windows.Forms.FlowLayoutPanel
$btnPanel.Location = New-Object System.Drawing.Point(10, 378)
$btnPanel.Size = New-Object System.Drawing.Size(944, 40)
$btnPanel.FlowDirection = "LeftToRight"
$btnPanel.Padding = 2

$upBtn = New-Object System.Windows.Forms.Button; $upBtn.Text = "⬆ 上移（优先级+）"; $upBtn.AutoSize = $true
$upBtn.Add_Click({ if ($grid.CurrentCell -ne $null) { Swap-Rows $grid.CurrentCell.RowIndex ($grid.CurrentCell.RowIndex - 1) } })
$downBtn = New-Object System.Windows.Forms.Button; $downBtn.Text = "⬇ 下移"; $downBtn.AutoSize = $true
$downBtn.Add_Click({ if ($grid.CurrentCell -ne $null) { Swap-Rows $grid.CurrentCell.RowIndex ($grid.CurrentCell.RowIndex + 1) } })

$testBtn = New-Object System.Windows.Forms.Button; $testBtn.Text = "测试选中行"; $testBtn.AutoSize = $true
$testBtn.Add_Click({
    if ($grid.CurrentCell -eq $null) { return }
    $grid.EndEdit()
    $r = $grid.CurrentCell.RowIndex
    $p = @{ enabled = $true
            base_url = [string]$grid.Rows[$r].Cells["base_url"].Value
            api_format = [string]$grid.Rows[$r].Cells["api_format"].Value
            api_key = [string]$grid.Rows[$r].Cells["api_key"].Value
            model = [string]$grid.Rows[$r].Cells["model"].Value
            extra = @{} }
    $extraRaw = [string]$grid.Rows[$r].Cells["extra"].Value
    if ($extraRaw.Trim() -ne "") {
        try { $p.extra = ConvertTo-HashtableDeep (ConvertFrom-Json $extraRaw) }
        catch { [void][System.Windows.Forms.MessageBox]::Show("扩展参数不是合法 JSON：`n$extraRaw", "测试中断"); return }
    }
    $res = Test-Endpoint $p
    $tag = if ($res.ok) { "✅ 通过" } else { "❌ 失败" }
    [void][System.Windows.Forms.MessageBox]::Show("$tag`n$($res.msg)", ("测试 " + $grid.Rows[$r].Cells["name"].Value))
})
$closeBtn = New-Object System.Windows.Forms.Button; $closeBtn.Text = "关闭"; $closeBtn.AutoSize = $true
$closeBtn.Add_Click({ $form.Close() })

[void]$btnPanel.Controls.Add($upBtn)
[void]$btnPanel.Controls.Add($downBtn)
[void]$btnPanel.Controls.Add($testBtn)
[void]$btnPanel.Controls.Add($closeBtn)

$hint = New-Object System.Windows.Forms.Label
$hint.Text = "KEY 明文存于本机配置文件；模型名/超时以各平台控制台为准；扩展参数=并入请求体的 JSON 对象（平台专属开关用）。　注：云端网格仍编辑旧版 llm.json（服务端 11-05 起现读 Local\lingxi\cloud-llm.conf，网格改动暂不影响服务端——编辑器迁移改造为规划池欠账）。"
$hint.Location = New-Object System.Drawing.Point(12, 424)
$hint.AutoSize = $true
$hint.ForeColor = [System.Drawing.Color]::Gray

# ---- 本地退路组 ----
$localGroup = New-Object System.Windows.Forms.GroupBox
$localGroup.Text = "本地大模型（llama.cpp :8080 · Qwen3-1.7B 常驻自启 · 逐键级 AI + 离线句级兜底）"
$localGroup.Location = New-Object System.Drawing.Point(10, 448)
$localGroup.Size = New-Object System.Drawing.Size(944, 150)

$localEnabled = New-Object System.Windows.Forms.CheckBox
$localEnabled.Text = "启用"; $localEnabled.Location = New-Object System.Drawing.Point(14, 22)
$localEnabled.AutoSize = $true
# 2026-11-22 起勾选态=真实进程态：llm.json 的 enabled 是 11-05 迁到
# cloud-llm.conf 前的旧字段，早已不代表运行态（主人据此误判"本地没在跑"，
# 实际 llama-server 常驻 + /health ok）。先赋值后挂事件，避免初始化触发保存。
$llamaProc = Get-Process llama-server -ErrorAction SilentlyContinue
$localEnabled.Checked = ($null -ne $llamaProc)
$localEnabled.Add_CheckedChanged({ Save-UiConfig | Out-Null })
$localGroup.Controls.Add($localEnabled)

# 实时状态行：进程 + :8080 /health 双探（打开即真实，不依赖旧字段）
$localLive = New-Object System.Windows.Forms.Label
$localLive.AutoSize = $true
$localLive.Location = New-Object System.Drawing.Point(90, 24)
try {
    $hh = Invoke-WebRequest -Uri "http://127.0.0.1:8080/health" -UseBasicParsing -TimeoutSec 2
    $localLive.ForeColor = [System.Drawing.Color]::ForestGreen
    $pidTxt = if ($llamaProc) { " · PID " + $llamaProc.Id } else { "" }
    $localLive.Text = ("运行中 · :8080 /health ok{0}" -f $pidTxt)
} catch {
    $localLive.ForeColor = [System.Drawing.Color]::Firebrick
    $localLive.Text = "未运行（进程不在或 :8080 无响应）——点「开/关 本地进程」拉起"
}
$localGroup.Controls.Add($localLive)

function New-LabeledBox([string]$label, [string]$value, [int]$x, [int]$y, [int]$w) {
    $l = New-Object System.Windows.Forms.Label
    $l.Text = $label; $l.AutoSize = $true
    $l.Location = New-Object System.Drawing.Point($x, ($y + 3))
    $t = New-Object System.Windows.Forms.TextBox
    $t.Location = New-Object System.Drawing.Point(($x + 66), $y)
    $t.Width = $w; $t.Text = $value
    $t.Add_LostFocus({ Save-UiConfig | Out-Null })
    return @($l, $t)
}

$pairUrl = New-LabeledBox "Base URL" ([string]$cfg.local.base_url) 90 46 200
$pairTimeout = New-LabeledBox "超时ms" ([string]$cfg.local.timeout_ms) 380 46 60
$pairFmt = New-LabeledBox "API 格式" ([string]$cfg.local.api_format) 540 46 100
$pairKey = New-LabeledBox "API KEY" ([string]$cfg.local.api_key) 90 80 200
$pairModel = New-LabeledBox "模型" ([string]$cfg.local.model) 380 80 140

foreach ($pair in @($pairUrl, $pairTimeout, $pairFmt, $pairKey, $pairModel)) {
    $localGroup.Controls.Add($pair[0])
    $localGroup.Controls.Add($pair[1])
}

$localTestBtn = New-Object System.Windows.Forms.Button
$localTestBtn.Text = "测试本地"; $localTestBtn.AutoSize = $true
$localTestBtn.Location = New-Object System.Drawing.Point(700, 76)
$localTestBtn.Add_Click({
    $p = @{ base_url = $pairUrl[1].Text; api_format = $pairFmt[1].Text; api_key = $pairKey[1].Text;
            model = $pairModel[1].Text; extra = @{} }
    $res = Test-Endpoint $p
    $tag = if ($res.ok) { "✅ 通过" } else { "❌ 失败" }
    [void][System.Windows.Forms.MessageBox]::Show("$tag`n$($res.msg)", "测试 本地退路")
})
$localGroup.Controls.Add($localTestBtn)

# ---- 本地大模型一键开关（2026-11-05 并入编辑器：独立桌面开关取消）----
# 单击 = 按勾选状态归一：勾选 → 拉起 llama-server 并等就绪；未勾选 → 停进程。
# 配置由 CheckedChanged 自动保存同步（llm.json local.enabled = 进程期望态）。
function Get-LlamaRunning { return [bool](Get-Process llama-server -ErrorAction SilentlyContinue) }
function Wait-LlamaReady([int]$seconds) {
    for ($i = 0; $i -lt $seconds; $i++) {
        try {
            $r = Invoke-WebRequest -Uri "http://127.0.0.1:8080/health" -UseBasicParsing -TimeoutSec 2
            if ($r.StatusCode -eq 200) { return $true }
        } catch { }
        Start-Sleep -Seconds 1
    }
    return $false
}

$localToggleBtn = New-Object System.Windows.Forms.Button
$localToggleBtn.Text = "开/关 本地进程"; $localToggleBtn.AutoSize = $true
$localToggleBtn.Location = New-Object System.Drawing.Point(795, 76)
$localToggleBtn.Add_Click({
    $grid.EndEdit()
    if ($localEnabled.Checked) {
        $localEnabled.Checked = $false
        Save-UiConfig | Out-Null
        if (Get-LlamaRunning) {
            Get-Process llama-server | Stop-Process -Force
            Start-Sleep -Seconds 1
        }
        $status.ForeColor = [System.Drawing.Color]::Gray
        $status.Text = "本地大模型已关闭（进程已停、显存已释放；云端照常服务，链尾无本地）"
    } else {
        $localEnabled.Checked = $true
        Save-UiConfig | Out-Null
        if (-not (Get-LlamaRunning)) {
            Start-Process cmd -ArgumentList "/c", ('"' + "C:\Users\tengd\models\llama-cpp\start-llama-server.cmd" + '"') -WindowStyle Hidden
        }
        $ready = Wait-LlamaReady 15
        if ($ready) {
            $status.ForeColor = [System.Drawing.Color]::Gray
            $status.Text = "本地大模型已开启（服务就绪 :8080）——云端全挂时作为链尾退路接客"
        } else {
            $status.ForeColor = [System.Drawing.Color]::Firebrick
            $status.Text = "已启用但服务未就绪（看 C:\Users\tengd\models\llama-cpp\llama-8080.log）"
        }
    }
})
$localGroup.Controls.Add($localToggleBtn)

$form.Controls.Add($status)
$form.Controls.Add($localGroup)
$form.Controls.Add($hint)
$form.Controls.Add($btnPanel)
$form.Controls.Add($grid)

# ---- 无 UI 自动保存验证：建窗 → 改值 → 存 → 回读断言 ----
if ($AutoSaveTest) {
    $form.Hide()
    # 先切探针路径再改值：改值会触发 CellValueChanged→自动保存，必须落探针文件
    $tmpOrig = $Script:ConfigPath
    $Script:ConfigPath = $env:TEMP + "\lingxi-llm-autosave-probe.json"
    if (Test-Path $Script:ConfigPath) { Remove-Item $Script:ConfigPath -Force }
    # 探针固定从模板起（与现役文件新旧无关），快照与表格一并重建
    $probeCfg = Read-Config
    $Script:LoadedProviders = $probeCfg.providers
    $Script:LoadedLocal = $probeCfg.local
    $Script:LoadedExtra = @{}
    foreach ($k in $probeCfg.Keys) { if (@("v","providers","local") -notcontains $k) { $Script:LoadedExtra[$k] = $probeCfg[$k] } }
    $grid.Rows.Clear()
    foreach ($p in $probeCfg.providers) {
        $extraText = if ($p.extra -and $p.extra.Count -gt 0) { $p.extra | ConvertTo-Json -Depth 4 -Compress } else { "" }
        $idx = $grid.Rows.Add($p.enabled -eq $true, $p.name, $p.base_url, $p.api_format, $p.api_key, $p.model, $p.timeout_ms, $extraText)
        $grid.Rows[$idx].Cells["api_format"].Value = $p.api_format
    }
    $grid.CurrentCell = $grid.Rows[1].Cells["model"]
    $grid.Rows[1].Cells["model"].Value = "autosave-probe-model"
    $grid.Rows[1].Cells["api_key"].Value = "probe-key-123"
    $grid.EndEdit()
    $ok = Save-UiConfig
    $back = Read-Config
    # 已知键正确写入 + 未知键（base_url_anthropic / voice 段）穿越保存存活
    $match = ($back.providers[1].model -eq "autosave-probe-model") -and ($back.providers[1].api_key -eq "probe-key-123") -and `
             $back.providers[1].ContainsKey("base_url_anthropic") -and ($back.providers[1].base_url_anthropic -eq $probeCfg.providers[1].base_url_anthropic) -and `
             ($back.voice.asr_model -eq $probeCfg.voice.asr_model) -and ($back.voice.tts_models.Count -eq 3)
    # 外部修改守卫：外部晚于基线 2s 写入 → 再保存应被拒（不覆盖外部新值）
    Start-Sleep -Seconds 3
    [System.IO.File]::WriteAllText($Script:ConfigPath, '{"external":true}')
    $rejected = -not (Save-UiConfig)
    $keptExternal = ((Get-Item $Script:ConfigPath).Length -lt 100)
    Remove-Item $Script:ConfigPath -Force
    $Script:ConfigPath = $tmpOrig
    if ($ok -and $match -and $rejected -and $keptExternal) {
        Write-Host "AutoSaveTest: PASS（已知键写入 + 未知键保活 + 外部修改守卫）"; $form.Dispose(); exit 0
    }
    Write-Host "AutoSaveTest: FAIL（saved=$ok match=$match rejected=$rejected keptExternal=$keptExternal）"; $form.Dispose(); exit 1
}

[void]$form.ShowDialog()
