# lingxi 输入法配置编辑器（WPF·Win11 深色卡片风，2026-12-21 第四轮定案）：
#   主人定案「使用 Win11 原生界面，适配性好」——视图层从 WinForms 迁 WPF：
#   布局单位=设备无关像素，DPI/缩放由系统处理（彻底终结 WinForms 三轮裁切史）；
#   深色主题（主人 UI 配色拍板黑色系）+ 圆角/深色标题栏走系统；窗口可拉伸。
#   三页版（2026-12-24 主人令：原「大模型」页按功能拆分——语音是一个整体功能）：
#   页1「逐键重排」= 状态行（「:8080 · 运行中/未运行」单行，5s 定时探测——
#     启停不入设置=Linux A31「不夺权」同哲学）+ 本地端点（local-llm.conf
#     首节 地址/超时可编辑、模型/PID=只读自动识别〔模型 conf 现值优先，手填改
#     文件；PID 报本机进程或端口监听者=一眼分辨 SSH 隧道/本地模型〕，server
#     每次调用现读=保存即生效；2026-12-24 主人令「参考 Linux 端的界面设置」
#     对齐、同日追加「模型按端口自动识别」+「PID 段自动识别」）；
#   页2「语音」= 语音识别 / 语音输入整理 / 上屏方式 三卡（12-24 主人令：模块
#     编号 ①②③ 撤除；同日晚令识别卡重构=卡题改「语音识别」，分「云端模型」
#     「本地模型」两级标题，云端组标题行最右「＋ 增加模型」钮=弹候选菜单勾入链
#     〔候选池下拉与「＋勾入」撤除〕；再晚令两卡卡化=卡题下加分隔线（与本地模型
#     上方线一致）+「云端模型」级标题行+云端链改页3 平台卡同款单行卡（题=平台名
#     +灰字副题「识别/整理 模型 · 超时Nms」+行内 ✕移出/▼下移/▲上移图标钮；
#     旧 ListBox/候选池/文字钮全撤，整理卡同构化+新增 btnLlmAddModel 同款弹菜单，
#     cleanupTitle 卡题去「· 云端」尾））
#     （直接上屏=缺省，弹编辑窗确认制=可选，写 input.conf「语音编辑窗」——
#     win 前端每会话现读、server 热重载，保存即生效）；
#   页3「模型配置」= 云端平台卡列表（2026-12-24 主人令「取消本地模型，仅保留
#     云端模型；界面按 Linux」对齐 settings/lingxi-settings.py PlatformRow 同款：
#     卡头 名称+整理·识别副题 / 删除·连接检测·下移·上移·展开五钮，展开 8 字段
#     名称/地址/API KEY(遮蔽+眼睛)/整理模型/整理超时/识别模型/识别超时/扩展参数，
#     500ms 去抖改动即存；本地模型卡撤除=llama/whisper 启停与「浏览」退出设置
#     〔Linux 同款哲学：llama 拉起归 start-llama-server.cmd，whisper 模型选择走
#     语音页「语音识别」卡、自启/拉起归脚本，勿重提〕；「＋新增平台」= 平台模板对话框
#     （2026-12-24 主人拍板：MiMo/GLM/DeepSeek 三平台固定参数内置，贴一个 key
#     即用；值与 Linux settings/lxconf.py 同源））。
# 数据流（清单/使用分离，2026-12-21 二/三轮定案，逻辑层零变化）：
#   清单 = %LOCALAPPDATA%\lingxi\cloud-models.conf（编辑器私有，按平台一行：
#     地址/key/extra 共用，整理模型/整理超时、识别模型/识别超时按角色分列；
#     server 不读本文件）。使用 = 语音页 识别/整理 两卡勾选+排序；保存时生成两条 server
#     现读服务链：整理序→cloud-llm.conf（模型/超时取整理列，extra 随行）、
#     识别序→cloud-asr.conf（取识别列，extra 不进识别链）。未勾选留清单不进链；
#     旧格式清单自动从两链重建+同名合并（行为零变化）。
#   语音页「语音识别」卡 本地模型组（2026-12-24 主人令「参考逐键重排设置，
#     显示状态和本地端点」对齐 Linux 语音页同轮定案；同日晚令再构）：标题行
#     即折叠头（「▾/▸ 本地模型 :9081 · 运行中/未运行/地址无效」，随页1 同一
#     5s 探测；点击开合，未运行/地址无效缺省折叠，运行态翻转时重置手动开合）
#     + 地址（含端口）可编辑 + 本地模型只读（按端口对号进程命令行 -m/--model
#     自检=PID 同款机制；远端/隧道无本机进程=「无法自检」；未运行显 voice.json
#     现值）+ PID 只读自动识别 + 超时（毫秒）可编辑——input.conf「语音本地
#     端点/语音本地超时毫秒」两键，server 转写臂每轮现读=保存即生效不须重启
#     （master 7db8170 顺带修：端点此前只在启动期读一次）。
#     〔同日晚令拍板：本地模型下拉与「选择即存→重启 whisper」撤除=编辑器从此
#     零 whisper 进程控制，切模型回归手改 voice.json，拉起/自启归脚本与 IME，
#     勿重提；更早同日令「模型选择收敛语音页一处」随之作废。〕
#   逐键级仅本地可行（2026-11-22 实测定案）不变；端点可配、模型自动识别（Linux
#     同款 local-llm.conf：模型留空=请求体不带 model〔本地 llama-server 口径〕、
#     超时 0=留空=服务端默认 250ms）；win 1.7B 仍常驻 :8080 = A9 唯一消费方。语音
#     整理已纯云端化（本地退路撤除）。
# 保存语义：**改动即存**；清单写前 .bak + 外部修改守卫；两条链=生成物，外部
#   改过则跳过重生成并提示，重开编辑器收编。
# 用法：edit-llm-config.ps1              打开图形界面
#       edit-llm-config.ps1 -SelfTest    无 UI 自检（迁移合并+生成+voice.json）
#       edit-llm-config.ps1 -TestLocal   无 UI 测本地大模型连通性（-TestUrl 可指定端点）
#       edit-llm-config.ps1 -AutoSaveTest 无 UI 验证自动保存真路径（探针文件断言）
#       edit-llm-config.ps1 -ProbeDlg    无 UI 构建模板对话框+页1 核联动（不显示）
param([switch]$SelfTest, [switch]$TestLocal, [string]$TestUrl, [switch]$AutoSaveTest, [switch]$ProbeDlg)

$ErrorActionPreference = "Stop"
$Script:LlmChainPath = Join-Path $env:LOCALAPPDATA "lingxi\cloud-llm.conf"
$Script:AsrChainPath = Join-Path $env:LOCALAPPDATA "lingxi\cloud-asr.conf"
$Script:RegistryPath = Join-Path $env:LOCALAPPDATA "lingxi\cloud-models.conf"
$Script:VoiceJsonPath = Join-Path $env:LOCALAPPDATA "lingxi\voice\voice.json"
$Script:InputConfPath = Join-Path $env:LOCALAPPDATA "lingxi\input.conf"
# 页1 本地端点（server local_llm.rs 同款：LINGXI_LOCAL_LLM_CHAIN 覆盖，缺省与
# cloud-llm.conf 同目录族）
$Script:LocalLlmPath = if ($env:LINGXI_LOCAL_LLM_CHAIN) { $env:LINGXI_LOCAL_LLM_CHAIN }
                       else { Join-Path $env:LOCALAPPDATA "lingxi\local-llm.conf" }
$Script:WhisperDir = Join-Path $env:LOCALAPPDATA "lingxi\voice\whisper"
$Script:WhisperModelsDir = Join-Path $Script:WhisperDir "models"
$Script:WhisperPort = 9081
$Script:WhisperDefaultModel = Join-Path $Script:WhisperModelsDir "ggml-large-v3-turbo-q5_0.bin"

# ---- 文件头样板 ----
$RegHeaderLines = @(
    "# 灵犀云端模型清单（配置编辑器数据源；server 不读本文件）。**按平台一行**：",
    "# 地址/key/extra 平台共用；整理模型/整理超时、识别模型/识别超时按角色分列，",
    "# 一个平台可同时提供两类模型（如 MiMo）。角色模型留空 = 该平台不参与该功能。",
    "# 编辑器保存时按「语音」页 识别/整理 两卡勾选顺序生成两条服务链：整理勾选 → cloud-llm.conf，",
    "# 识别勾选 → cloud-asr.conf。清单=全部已配置，勾选=实际使用（未勾选不进链）。",
    "# 字段: 名称 / 地址 / 整理模型 / 整理超时(毫秒) / 识别模型 / 识别超时(毫秒) /",
    "#       key / extra(单行 JSON，仅整理请求体)。手改请先关编辑器（打开期间被覆盖）。",
    "# 图形入口：任务栏中/英图标右键菜单 →「配置」。"
)
$LlmChainHeaderLines = @(
    "# 灵犀云端整理链——由配置编辑器生成（清单 cloud-models.conf 中勾入「整理模型」",
    "# 的平台，顺序=「语音」页「语音输入整理」列表序）。server 每次调用现读本文件，保存即生效无需重启。",
    "# 按节序依次尝试：某平台挂了/超时/key 错自动换下一个；断网无需整理——全部",
    "# 失败自动上屏语音原文（2026-12-21 主人拍板，本地 1.7B 整理退路已撤）。",
    "# 字段: 名称 / 地址 / 模型 / key / 超时(毫秒) / extra(单行 JSON，浅并入请求体)。",
    "# 地址 = 完整请求路径（server 不自动拼 /v1/chat/completions）；超时空白=服务端默认。",
    "# 加平台/调序/勾选：任务栏中/英图标右键 →「配置」（勿手改本文件，编辑器会按",
    "# 清单重新生成）。他机要本地整理退路：「模型配置」页新增平台（地址",
    "#   http://127.0.0.1:8080/v1/chat/completions  整理模型随便填  超时 2000）勾入即可。"
)
$AsrChainHeaderLines = @(
    "# 灵犀云端识别链——由配置编辑器生成（清单 cloud-models.conf 中勾入「识别模型」",
    "# 的平台，顺序=「语音」页「语音识别」列表序）。本地 whisper 失败/未配置，或录音>60s 时按序",
    "# 启用；协议 = chat/completions + input_audio（MiMo ASR 同款）。",
    "# 字段: 名称 / 地址 / 模型 / key / 超时(毫秒)。地址 = 完整请求路径。",
    "# extra 不进识别链（仅整理请求体）。维护走编辑器：「模型配置」页加平台填「识别模型」，",
    "# 「语音」页「语音识别」卡勾选排序。"
)

$utf8NoBomEnc = New-Object System.Text.UTF8Encoding($false)

function ConvertTo-HashtableDeep($obj) {
    # PSCustomObject -> hashtable（递归），extra 校验用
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
    return $obj
}

function Read-ConfFile([string]$path) {
    # 节式 conf -> 有序列表（解析宽容度对齐 server/src/llm_chain.rs load_file）：
    # #/; 注释忽略、节序=链序、空地址节丢弃、值可带一层引号、未知键忽略。
    # 链文件字段=模型/超时；清单文件=整理模型/整理超时/识别模型/识别超时（平台中心）
    $out = @()
    if (-not (Test-Path $path)) { return ,$out }
    $cur = $null
    foreach ($raw in [System.IO.File]::ReadAllLines($path)) {
        $line = $raw.Trim()
        if ($line -eq "" -or $line.StartsWith("#") -or $line.StartsWith(";")) { continue }
        if ($line.StartsWith("[") -and $line.EndsWith("]")) {
            if ($cur) { $out += ,$cur }
            $cur = @{ name = $line.Substring(1, $line.Length - 2).Trim()
                      type = ""; url = ""; model = ""; key = ""; timeout = ""; extra = ""
                      llm_model = ""; llm_timeout = ""; asr_model = ""; asr_timeout = "" }
            continue
        }
        if ($null -eq $cur) { continue }
        $eq = $line.IndexOf("=")
        if ($eq -lt 1) { continue }
        $k = $line.Substring(0, $eq).Trim().ToLower()
        $v = $line.Substring($eq + 1).Trim()
        if ($v.Length -ge 2 -and (($v.StartsWith('"') -and $v.EndsWith('"')) -or
                                  ($v.StartsWith("'") -and $v.EndsWith("'")))) {
            $v = $v.Substring(1, $v.Length - 2)
        }
        switch ($k) {
            { $_ -in @("名称", "名字", "name") }          { $cur.name = $v }
            { $_ -in @("类型", "type") }                  { $cur.type = $v }
            { $_ -in @("地址", "url", "endpoint") }       { $cur.url = $v }
            { $_ -in @("模型", "model") }                 { $cur.model = $v }
            { $_ -in @("key", "api_key", "apikey") }      { $cur.key = $v }
            { $_ -in @("超时", "timeout", "timeout_ms") } { $cur.timeout = $v }
            "extra"                                       { $cur.extra = $v }
            { $_ -in @("整理模型", "llm_model") }         { $cur.llm_model = $v }
            { $_ -in @("整理超时", "llm_timeout") }       { $cur.llm_timeout = $v }
            { $_ -in @("识别模型", "asr_model") }         { $cur.asr_model = $v }
            { $_ -in @("识别超时", "asr_timeout") }       { $cur.asr_timeout = $v }
        }
    }
    if ($cur) { $out += ,$cur }
    return ,$out
}

function Save-ConfFile([string]$path, $rows, $headerLines) {
    # 节式 conf 写盘（.bak 备份 + 无 BOM UTF-8——server read_to_string 对 BOM
    # 会破坏首节节名；无 BOM 同为 ime_lingxi.py json.load 所需）。
    # 按行内实际存在的字段写：链行=model/timeout，平台行=角色四字段
    $dir = Split-Path $path
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    if (Test-Path $path) { Copy-Item $path "$path.bak" -Force }
    $sb = New-Object System.Text.StringBuilder
    foreach ($line in $headerLines) { [void]$sb.AppendLine($line) }
    [void]$sb.AppendLine("")
    $i = 0
    foreach ($p in $rows) {
        $i++
        $sec = "$($p.name)".Trim()
        if ($sec -eq "") { $sec = "平台$i" }
        [void]$sb.AppendLine("[$sec]")
        [void]$sb.AppendLine(("名称 = " + "$($p.name)".Trim()))
        [void]$sb.AppendLine(("地址 = " + "$($p.url)".Trim()))
        foreach ($pair in @(@("模型", "model"), @("超时", "timeout"),
                            @("整理模型", "llm_model"), @("整理超时", "llm_timeout"),
                            @("识别模型", "asr_model"), @("识别超时", "asr_timeout"))) {
            $fv = "$($p.($pair[1]))".Trim()
            if ($fv -ne "") { [void]$sb.AppendLine(($pair[0] + " = " + $fv)) }
        }
        [void]$sb.AppendLine(("key = " + "$($p.key)".Trim()))
        if ("$($p.extra)".Trim() -ne "") { [void]$sb.AppendLine(("extra = " + "$($p.extra)".Trim())) }
        [void]$sb.AppendLine("")
    }
    [System.IO.File]::WriteAllText($path, $sb.ToString(), $utf8NoBomEnc)
}

function Get-MtimeUtc([string]$path) {
    if (Test-Path $path) { return (Get-Item $path).LastWriteTimeUtc }
    return [DateTime]::MinValue
}

function Test-ExternalEdit([string]$path, $baseline) {
    # 外部修改守卫：只拦「晚于基线 2s」的外部写入（NTFS 时间戳惰性刷新需容差）
    if ((Test-Path $path) -and $baseline -ne [DateTime]::MinValue) {
        return ((Get-Item $path).LastWriteTimeUtc -gt $baseline.AddSeconds(2))
    }
    return $false
}

function Has-LlmRole($r) { return ([string]$r.llm_model).Trim() -ne "" }
function Has-AsrRole($r) { return ([string]$r.asr_model).Trim() -ne "" }

function Find-Platform([string]$name) {
    foreach ($r in $Script:Registry) {
        if (([string]$r.name).Trim() -eq $name) { return $r }
    }
    return $null
}

function New-PlatformRow {
    return @{ name = ""; url = ""; key = ""; extra = ""
              llm_model = ""; llm_timeout = ""; asr_model = ""; asr_timeout = "" }
}

# ---- 平台模板（2026-12-24 主人拍板「MiMo/GLM/DeepSeek 固定参数，下次贴一个 key
#      即用」；值=主人实机现役参数，与 Linux settings/lxconf.py PLATFORM_PRESETS
#      同源同值——改这里必须两边一起改）----
$Script:PlatformPresets = [ordered]@{
    "MiMo Coding Plan" = @{
        url = "https://token-plan-cn.xiaomimimo.com/v1/chat/completions"
        llm_model = "mimo-v2.6-flash"; llm_timeout = "10000"
        asr_model = "mimo-v2.5-asr"; asr_timeout = "25000"
        extra = '{"thinking":{"type":"disabled"}}' }
    "GLM Coding Plan" = @{
        url = "https://open.bigmodel.cn/api/coding/paas/v4/chat/completions"
        llm_model = "glm-5.3-flash"; llm_timeout = ""
        asr_model = ""; asr_timeout = ""
        extra = '{"thinking":{"type":"disabled"}}' }
    "DeepSeek" = @{
        url = "https://api.deepseek.com/chat/completions"
        llm_model = "deepseek-flash"; llm_timeout = "10000"
        asr_model = ""; asr_timeout = ""
        extra = '{"thinking":{"type":"disabled"}}' }
}

function Get-PresetNames {
    # 模板名清单（对话框下拉序=插入序）
    return @($Script:PlatformPresets.Keys)
}

function Invoke-PresetApply($Rows, $SelLlm, $SelAsr, [string]$name, [string]$key,
                            [bool]$joinLlm, [bool]$joinAsr) {
    # 模板落地（对齐 Linux lxconf.preset_apply 同语义）：地址/两角色模型/超时/extra
    # 恒吸附模板固定值。同名平台已存在 → 参数刷新、key 有输入才覆盖、勾选保留并
    # 按需补勾（换 key 即续用）；不存在 → 新建并按勾选入链。name 不在模板表=空白
    # 平台（唯一命名 新平台/新平台2…，key 有输入随行）。join 仅在平台提供对应角色
    # 模型时生效。集合参数化=GUI 与 SelfTest 共用（GUI 传 $Script:Rows/SelLlm/
    # SelAsr，SelfTest 传探针集合）。返回 @{ created; msg; row }。
    $key = "$key".Trim()
    if (-not $Script:PlatformPresets.Contains($name)) {
        $taken = @{}
        foreach ($r in $Rows) { $t = ([string]$r.name).Trim(); if ($t -ne "") { $taken[$t] = $true } }
        $nm, $i = "新平台", 2
        while ($taken.ContainsKey($nm)) { $nm = "新平台$i"; $i++ }
        $row = [PSCustomObject]@{ name = $nm; llm_model = ""; llm_timeout = ""
                                  asr_model = ""; asr_timeout = ""
                                  url = ""; key = $key; extra = "" }
        [void]$Rows.Add($row)
        return @{ created = $true; msg = "已新增「$nm」（空白，参数待填）"; row = $row }
    }
    $tpl = $Script:PlatformPresets[$name]
    $row = $null
    foreach ($r in $Rows) { if (([string]$r.name).Trim() -eq $name) { $row = $r; break } }
    $created = $null -eq $row
    if ($created) {
        $row = [PSCustomObject]@{ name = $name; llm_model = ""; llm_timeout = ""
                                  asr_model = ""; asr_timeout = ""
                                  url = ""; key = $key; extra = "" }
        [void]$Rows.Add($row)
    } elseif ($key -ne "") {
        $row.key = $key
    }
    $row.url = ([string]$tpl.url).Trim()
    $row.llm_model = ([string]$tpl.llm_model).Trim()
    $row.llm_timeout = ([string]$tpl.llm_timeout).Trim()
    $row.asr_model = ([string]$tpl.asr_model).Trim()
    $row.asr_timeout = ([string]$tpl.asr_timeout).Trim()
    $row.extra = ([string]$tpl.extra).Trim()
    $joined = @()
    if ($joinLlm -and $row.llm_model -ne "" -and -not $SelLlm.Contains($name)) {
        [void]$SelLlm.Add($name); $joined += "整理"
    }
    if ($joinAsr -and $row.asr_model -ne "" -and -not $SelAsr.Contains($name)) {
        [void]$SelAsr.Add($name); $joined += "识别"
    }
    if ($created) {
        $tail = if ($joined.Count -gt 0) { "并勾入" + ($joined -join "、") + "链" } else { "" }
        $msg = "已新增「$name」（固定参数就位）" + $(if ($tail) { "，$tail" } else { "，未勾链" })
        if ($key -eq "") { $msg += "；key 待填" }
    } else {
        $tail = if ($joined.Count -gt 0) { "并补勾入" + ($joined -join "、") + "链" } else { "勾选保留" }
        $msg = "已刷新「$name」固定参数（$tail" +
               $(if ($key -ne "") { "；key 已更新）" } else { "；key 未改动）" })
    }
    return @{ created = $created; msg = $msg; row = $row }
}

$Script:SelLlm = New-Object System.Collections.ArrayList
$Script:SelAsr = New-Object System.Collections.ArrayList
$Script:Registry = @()
$Script:RegMtime = [DateTime]::MinValue
$Script:LlmMtime = [DateTime]::MinValue
$Script:AsrMtime = [DateTime]::MinValue

function Load-All {
    # 清单加载（旧格式「类型列」或缺失 → 从两条链重建并合并同名平台：整理链给
    # 整理模型/整理超时，识别链并识别模型/识别超时；勾选态=现链节名序，链里有
    # 清单没有的平台按原文导入——外部手改收编点）
    $Script:Registry = @()
    # 注意勿写 @(Read-ConfFile ...)：函数逗号返回已保数组形，@() 反而嵌套一层
    $regRows = Read-ConfFile $Script:RegistryPath
    $newFormat = $false
    foreach ($r in $regRows) {
        if (Has-LlmRole $r -or Has-AsrRole $r) { $newFormat = $true; break }
    }
    if ($newFormat) {
        foreach ($r in $regRows) { $Script:Registry += ,$r }
    } else {
        foreach ($r in (Read-ConfFile $Script:LlmChainPath)) {
            $nm = ([string]$r.name).Trim()
            if ($nm -eq "" -or ([string]$r.url).Trim() -eq "") { continue }
            $p = New-PlatformRow
            $p.name = $nm; $p.url = [string]$r.url; $p.key = [string]$r.key; $p.extra = [string]$r.extra
            $p.llm_model = [string]$r.model; $p.llm_timeout = [string]$r.timeout
            $Script:Registry += ,$p
        }
        foreach ($r in (Read-ConfFile $Script:AsrChainPath)) {
            $nm = ([string]$r.name).Trim()
            if ($nm -eq "" -or ([string]$r.url).Trim() -eq "") { continue }
            $exist = Find-Platform $nm
            if ($exist) {
                $exist.asr_model = [string]$r.model; $exist.asr_timeout = [string]$r.timeout
            } else {
                $p = New-PlatformRow
                $p.name = $nm; $p.url = [string]$r.url; $p.key = [string]$r.key
                $p.asr_model = [string]$r.model; $p.asr_timeout = [string]$r.timeout
                $Script:Registry += ,$p
            }
        }
        Save-ConfFile $Script:RegistryPath $Script:Registry $RegHeaderLines
    }
    foreach ($r in (Read-ConfFile $Script:LlmChainPath)) {
        $nm = ([string]$r.name).Trim()
        if ($nm -eq "") { continue }
        [void]$Script:SelLlm.Add($nm)
        if ($null -eq (Find-Platform $nm)) {
            $p = New-PlatformRow
            $p.name = $nm; $p.url = [string]$r.url; $p.key = [string]$r.key; $p.extra = [string]$r.extra
            $p.llm_model = [string]$r.model; $p.llm_timeout = [string]$r.timeout
            $Script:Registry += ,$p
        }
    }
    foreach ($r in (Read-ConfFile $Script:AsrChainPath)) {
        $nm = ([string]$r.name).Trim()
        if ($nm -eq "") { continue }
        [void]$Script:SelAsr.Add($nm)
        if ($null -eq (Find-Platform $nm)) {
            $p = New-PlatformRow
            $p.name = $nm; $p.url = [string]$r.url; $p.key = [string]$r.key
            $p.asr_model = [string]$r.model; $p.asr_timeout = [string]$r.timeout
            $Script:Registry += ,$p
        }
    }
    $Script:RegMtime = Get-MtimeUtc $Script:RegistryPath
    $Script:LlmMtime = Get-MtimeUtc $Script:LlmChainPath
    $Script:AsrMtime = Get-MtimeUtc $Script:AsrChainPath
}

function Move-Sel([System.Collections.ArrayList]$list, [int]$idx, [int]$newIdx) {
    if ($idx -lt 0 -or $idx -ge $list.Count) { return }
    $newIdx = [Math]::Max(0, [Math]::Min($list.Count - 1, $newIdx))
    if ($idx -eq $newIdx) { return }
    $v = $list[$idx]
    $list.RemoveAt($idx)
    $list.Insert($newIdx, $v)
}

function Prune-Sel {
    # 勾选态修剪：平台不在清单或对应角色模型已清空 → 自动移出勾选（返回提示列表）
    $warn = @()
    for ($i = $Script:SelLlm.Count - 1; $i -ge 0; $i--) {
        $p = Find-Platform $Script:SelLlm[$i]
        if ($null -eq $p -or -not (Has-LlmRole $p)) {
            $warn += "整理勾选「$($Script:SelLlm[$i])」的平台已无整理模型，自动移出"
            $Script:SelLlm.RemoveAt($i)
        }
    }
    for ($i = $Script:SelAsr.Count - 1; $i -ge 0; $i--) {
        $p = Find-Platform $Script:SelAsr[$i]
        if ($null -eq $p -or -not (Has-AsrRole $p)) {
            $warn += "识别勾选「$($Script:SelAsr[$i])」的平台已无识别模型，自动移出"
            $Script:SelAsr.RemoveAt($i)
        }
    }
    return ,$warn
}

# 云端链双角色元数据（2026-12-24 晚令整理卡同构化：识别/整理共用一套卡化件；
# model/timeout=清单行字段名，label=文案角色名。Linux lxconf.chain_candidates
# 同语义对位件在 win 侧的实现即凭此表分派）
$Script:ChainRoles = @{
    asr = @{ model = "asr_model"; timeout = "asr_timeout"; label = "识别" }
    llm = @{ model = "llm_model"; timeout = "llm_timeout"; label = "整理" }
}

# 勾选序集合取用口径（2026-12-24 卡化轮实锤坑，AutoSaveTest 卡片行点击组
# 抓住）：SelAsr/SelLlm 的**变更**操作必须直接写在 $Script: 变量上（成员访问
# 或传参），双角色分派=按 role 双分支直写——赋值中转（$sel = if …/函数
# return ,$list）会把 ArrayList 展平成元素快照数组（PS 赋值对右侧 IEnumerable
# 枚举一层，函数输出流递归展平），引用丢失 Remove/Move 全落空。只读枚举与
# .Count 不受影响。

function Get-ChainCandidates([string]$role) {
    # 「云端模型」组可增加的平台=清单中带对应角色模型、未勾入（数据级函数，
    # SelfTest 直测；2026-12-24 晚令「＋ 增加模型」弹菜单用，同日晚整理卡
    # 同构化=双角色。原 Get-AsrCandidates 单角色版随撤）
    $out = @()
    foreach ($r in $Script:Registry) {
        $nm = ([string]$r.name).Trim()
        $has = if ($role -eq "asr") { Has-AsrRole $r } else { Has-LlmRole $r }
        $in = if ($role -eq "asr") { $Script:SelAsr -contains $nm } else { $Script:SelLlm -contains $nm }
        if ($has -and -not $in) { $out += $nm }
    }
    return $out
}

# ---- voice.json（本地识别模型 + local_asr 自启标志；编辑器 UI 写入口已随
#      2026-12-24 晚令「本地模型按端口自行检测」撤除，读写件保留=探针与外部
#      脚本/手改口径）----
function Read-VoiceJson {
    # voice.json 的 model 字段（空串 = 未设）。文件须无 BOM（ime_lingxi.py
    # 以 encoding="utf-8" 读，BOM 会让 json.load 抛错静默落默认模型）。
    if (-not (Test-Path $Script:VoiceJsonPath)) { return "" }
    try {
        return [string]((Get-Content $Script:VoiceJsonPath -Raw -Encoding UTF8 |
                         ConvertFrom-Json).model)
    } catch { return "" }
}

function Read-VoiceJsonFlag {
    # voice.json 的 local_asr 布尔（缺=关）。2026-12-22 主人拍板：本地识别
    # 默认关、备而不用——开关开才允许 prewarm/开机自启拉起 whisper-server
    #（ime_lingxi._local_asr_enabled 同款语义）。
    if (-not (Test-Path $Script:VoiceJsonPath)) { return $false }
    try {
        return [bool]((Get-Content $Script:VoiceJsonPath -Raw -Encoding UTF8 |
                       ConvertFrom-Json).local_asr)
    } catch { return $false }
}

function Write-VoiceJson([string]$model) {
    $dir = Split-Path $Script:VoiceJsonPath
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    # local_asr 保留现值：切模型不碰开关（缺=关）
    $json = ConvertTo-Json @{ model = $model; local_asr = (Read-VoiceJsonFlag) } -Compress
    [System.IO.File]::WriteAllText($Script:VoiceJsonPath, $json, $utf8NoBomEnc)
}

function Write-VoiceJsonFlag([bool]$on) {
    # 只改 local_asr，model 保留现值（编辑器 UI 入口已随 2026-12-24 本地卡撤除，
    # AutoSaveTest 探针与外部脚本仍用）
    $dir = Split-Path $Script:VoiceJsonPath
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    $json = ConvertTo-Json @{ model = (Read-VoiceJson); local_asr = $on } -Compress
    [System.IO.File]::WriteAllText($Script:VoiceJsonPath, $json, $utf8NoBomEnc)
}

# ---- input.conf 单键读写泛化（2026-12-24 语音本地端点轮；「语音编辑窗」
#      用例委托同件=单一实现防漂移；Linux lxconf read/set_input_key 同语义）----
function Read-InputKey {
    param([string[]]$Keys, [switch]$LastWins)
    # 单键读：空行/注释行跳过；键名不分大小写（中文键全等、ASCII 别名忽略
    # 大小写=server eq_ignore_ascii_case）；缺省=首个非空值生效（server
    # scan_local_asr 口径——空值命中不定档继续扫）；-LastWins=末个命中生效
    # （「语音编辑窗」后行覆盖口径，server 同语义）；文件缺失/无命中 = ""
    if (-not (Test-Path $Script:InputConfPath)) { return "" }
    $keysL = @($Keys | ForEach-Object { "$_".ToLowerInvariant() })
    $val = ""
    foreach ($raw in [System.IO.File]::ReadAllLines($Script:InputConfPath)) {
        $line = $raw.Trim()
        if ($line -eq "" -or $line.StartsWith("#") -or $line.StartsWith(";")) { continue }
        $eq = $line.IndexOf("=")
        if ($eq -lt 1) { continue }
        $k = $line.Substring(0, $eq).Trim().ToLowerInvariant()
        if ($keysL -contains $k) {
            $v = $line.Substring($eq + 1).Trim()
            if ($LastWins) { $val = $v }
            elseif ($v -ne "") { return $v }
        }
    }
    return $val
}

function Write-InputKey {
    param([string]$Key, [string[]]$Aliases, [string]$Comment, [string]$Value,
          [string[]]$NewFileLines)
    # 只动 $Key 行（中文键与各别名同键）：首行命中=原位替换（换写中文键=别名
    # 行收敛），其余同键命中行丢弃（防后行覆盖回写值）；无该行则文末追加（空行
    # + $Comment 注释行，$Comment 空=只补键行）。其余行、BOM、换行风格原样
    # 保留；文件缺失=按 $NewFileLines 建新（调用方给缺省头；写入值随后走同一
    # 原位替换回路=落盘形状单一路径）。
    $dir = Split-Path $Script:InputConfPath
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    $utf8Bom = New-Object System.Text.UTF8Encoding($true)
    if (-not (Test-Path $Script:InputConfPath)) {
        $seed = @($NewFileLines)
        if ($seed.Count -eq 0) { $seed = @("# 灵犀输入法配置（win 前端与 server 共读）") }
        [System.IO.File]::WriteAllText($Script:InputConfPath,
            (($seed -join "`r`n") + "`r`n"), $utf8NoBomEnc)
    }
    $bytes = [System.IO.File]::ReadAllBytes($Script:InputConfPath)
    $hasBom = ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and
               $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF)
    $enc = if ($hasBom) { $utf8Bom } else { $utf8NoBomEnc }
    $text = [System.IO.File]::ReadAllText($Script:InputConfPath, $enc)
    $nl = if ($text.Contains("`r`n")) { "`r`n" } else { "`n" }
    $newLine = "$Key = $Value"
    $keysHit = (@($Key) + @($Aliases) |
                ForEach-Object { "$_".ToLowerInvariant() } |
                Select-Object -Unique)
    $lines = $text -split "`r`n|`n"
    $out = New-Object System.Collections.Generic.List[string]
    $replaced = $false
    foreach ($line in $lines) {
        $t = $line.Trim()
        $hit = $false
        if ($t -ne "" -and -not $t.StartsWith("#") -and -not $t.StartsWith(";")) {
            $eq = $t.IndexOf("=")
            if ($eq -ge 1) {
                $k = $t.Substring(0, $eq).Trim().ToLowerInvariant()
                $hit = ($keysHit -contains $k)
            }
        }
        if ($hit) {
            if (-not $replaced) { $out.Add($newLine); $replaced = $true }
            continue   # 其余同键行丢弃
        }
        $out.Add($line)
    }
    if (-not $replaced) {
        if ($out.Count -gt 0 -and $out[$out.Count - 1].Trim() -ne "") { $out.Add("") }
        if ("$Comment" -ne "") { $out.Add("# " + $Comment) }
        $out.Add($newLine)
    }
    [System.IO.File]::WriteAllText($Script:InputConfPath,
        (($out -join $nl) + $nl), $enc)
}

# ---- input.conf「语音编辑窗」（「语音」页「上屏方式」卡开关，2026-12-24）----
function Read-VoiceEditorConf {
    # 缺省关=直接上屏（2026-12-24 主人拍板缺省反转；编辑窗确认制转可选）。
    # 委托 Read-InputKey -LastWins（后行覆盖=server 同语义）；真值表与旧实现
    # 逐字等价（1/true/on/开；无键/空值=False）。
    $v = (Read-InputKey -Keys @("语音编辑窗", "voice_editor") -LastWins).ToLowerInvariant()
    return (@("1", "true", "on", "开") -contains $v)
}

function Write-VoiceEditorConf([bool]$on) {
    # 委托 Write-InputKey（原位替换/同键收敛/追加带注释/BOM+CRLF 保留=全同件）；
    # 新建文件种子=旧实现三行原样（含缺省键行），SelfTest 回路断言=等价证明。
    Write-InputKey -Key "语音编辑窗" -Aliases @("voice_editor") `
        -Comment "语音上屏编辑窗（2026-12-24 缺省 0=直接上屏；1=弹编辑窗确认制）" `
        -Value $(if ($on) { "1" } else { "0" }) `
        -NewFileLines @("# 灵犀输入法配置（win 前端与 server 共读）",
                        "# 语音编辑窗：0=直接上屏（缺省）；1=弹编辑窗确认制",
                        "语音编辑窗 = 0")
}

# ---- local-llm.conf（页1「本地端点」；server local_llm.rs 每次调用现读首节，
#      改完保存即生效——与 Linux lxconf.read/write_local_llm 同语义）----
$LocalLlmHeaderLines = @(
    "# 灵犀逐键重排本地端点（server 每次调用现读首节，保存即生效）。",
    "# 地址 = 基址（含端口；server 缺省拼 /v1/chat/completions，显式路径按完整",
    "#   请求路径用）；模型留空 = 请求体不带 model（本地 llama-server 口径，",
    "#   缺省推荐——配置编辑器只读自动识别展示；手填则请求体带该 model）；",
    "# 超时(毫秒)留空 = 服务端默认 250ms。图形入口：任务栏右键 →「配置」→「逐键重排」页。"
)

function Read-LocalLlmConf {
    # 首节三字段；文件缺失/无节 → 缺省端点（lxconf.read_local_llm 同款）
    $rows = Read-ConfFile $Script:LocalLlmPath
    if ($rows.Count -gt 0) { return $rows[0] }
    return @{ name = "本地重排"; type = ""; url = "http://127.0.0.1:8080"; model = ""
              key = ""; timeout = ""; extra = ""
              llm_model = ""; llm_timeout = ""; asr_model = ""; asr_timeout = "" }
}

function Get-LocalLlmHeader {
    # 原文件头注释保留（lxconf._leading_header 同款：首节行前全保留、去尾空行；
    # 无文件/无头 → 缺省头）
    if (-not (Test-Path $Script:LocalLlmPath)) { return ,$LocalLlmHeaderLines }
    $out = New-Object System.Collections.Generic.List[string]
    foreach ($raw in [System.IO.File]::ReadAllLines($Script:LocalLlmPath)) {
        if ($raw.TrimStart().StartsWith("[")) { break }
        [void]$out.Add($raw)
    }
    while ($out.Count -gt 0 -and ($out[$out.Count - 1]).Trim() -eq "") { $out.RemoveAt($out.Count - 1) }
    if ($out.Count -eq 0) { return ,$LocalLlmHeaderLines }
    return ,$out.ToArray()
}

function Write-LocalLlmConf([string]$url, [string]$model, [string]$timeout) {
    # 改首节 地址/模型/超时，头注释与其余节保留（lxconf.write_local_llm 同款）；
    # 生成口径=Save-ConfFile 现有（名称/地址恒写、模型/超时非空才写=Linux 同款；
    # timeout 传 "" 即留空）
    $rows = Read-ConfFile $Script:LocalLlmPath
    if ($rows.Count -eq 0) {
        $rows = @(@{ name = "本地重排"; type = ""; url = ""; model = ""; key = ""; timeout = ""
                     extra = ""; llm_model = ""; llm_timeout = ""; asr_model = ""; asr_timeout = "" })
    }
    $rows[0].url = ([string]$url).Trim()
    $rows[0].model = ([string]$model).Trim()
    $rows[0].timeout = ([string]$timeout).Trim()
    Save-ConfFile $Script:LocalLlmPath $rows (Get-LocalLlmHeader)
}

function Normalize-RerankTimeout([string]$text) {
    # 页1 超时输入 → @{ conf; display }（Linux SpinRow 0..60000 口径：非负整数
    # 才有效、0=留空〔conf 传 ""，服务端默认 250ms〕、超界 clamp；无效输入
    # $null =回弹上一有效值不写盘）
    $t = ([string]$text).Trim()
    if ($t -notmatch '^\d+$') { return $null }
    $v = 0L
    if (-not [long]::TryParse($t, [ref]$v)) { return $null }
    if ($v -gt 60000) { $v = 60000 }
    if ($v -gt 0) { return @{ conf = "$v"; display = "$v" } }
    return @{ conf = ""; display = "0" }
}

function Normalize-AsrTimeout([string]$text) {
    # 页2 本地转写超时输入 → @{ conf; display }（Linux SpinRow 0..120000 步进
    # 500 口径：非负整数才有效、超界 clamp 120000；0=显式「服务端默认 25000」
    # 档照写 conf〔与页1 重排超时 0=留空不同：server 对超时键 0/空同义，写 0
    # 表达已表态；Linux 语音页 _write_local_asr str(val) 同款〕；空文本=未设档
    # 显示 0；无效输入 $null=回弹上一有效值不写盘）
    $t = ([string]$text).Trim()
    if ($t -eq "") { return @{ conf = "0"; display = "0" } }
    if ($t -notmatch '^\d+$') { return $null }
    $v = 0L
    if (-not [long]::TryParse($t, [ref]$v)) { return $null }
    if ($v -gt 120000) { $v = 120000 }
    return @{ conf = "$v"; display = "$v" }
}

function Get-LlamaBaseUrl {
    # local-llm.conf 首个非空地址（去尾 /），缺省 env → http://127.0.0.1:8080
    #（lxconf.llama_base_url 同款）
    foreach ($r in (Read-ConfFile $Script:LocalLlmPath)) {
        $u = ([string]$r.url).Trim()
        if ($u -ne "") { return $u.TrimEnd("/") }
    }
    if ($env:LINGXI_LOCAL_LLM_URL) { return ("$($env:LINGXI_LOCAL_LLM_URL)").TrimEnd("/") }
    return "http://127.0.0.1:8080"
}

function Get-LlamaStatus {
    # :8080 只读状态（lxconf.llama_status 同款：/health + /v1/models 取现役
    # 模型名；PID=Get-Process llama-server；listener=端口监听者进程名——
    # 无本机 llama 进程而端口在听 = 隧道/远端形态，主人 12-24 令据此展示区分。
    # 此处不碰进程；启停已随页3 本地卡撤出设置=Linux 同款不夺权）
    $base = Get-LlamaBaseUrl
    $res = @{ running = $false; model = ""; pid = ""; url = $base; listener = "" }
    try {
        $r = Invoke-WebRequest -Uri "$base/health" -UseBasicParsing -TimeoutSec 2
        $res.running = ($r.StatusCode -eq 200)
    } catch { return $res }
    try {
        $r2 = Invoke-WebRequest -Uri "$base/v1/models" -UseBasicParsing -TimeoutSec 3
        $j = ConvertFrom-Json $r2.Content
        $arr = $j.models
        if (-not $arr) { $arr = $j.data }
        if ($arr -and @($arr).Count -gt 0) {
            $m = @($arr)[0]
            $res.model = [string]$m.name
            if (("$($res.model)").Trim() -eq "") { $res.model = [string]$m.id }
        }
    } catch { }
    $proc = Get-Process llama-server -ErrorAction SilentlyContinue
    if ($proc) { $res.pid = ($proc.Id -join "/") }
    # 监听者兜底（pid 空但端口在听 → 报监听进程名=隧道/远端可辨）；端口取地址
    # 显式端口，缺省 8080
    if ($res.pid -eq "") {
        $port = 8080
        try { $u = [uri]$base; if ($u.Port -gt 0) { $port = $u.Port } } catch { }
        try {
            $conn = Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction Stop |
                    Select-Object -First 1
            if ($conn) {
                $lp = Get-Process -Id $conn.OwningProcess -ErrorAction SilentlyContinue
                if ($lp) { $res.listener = "$($lp.ProcessName)（PID $($lp.Id)）" }
            }
        } catch { }
    }
    return $res
}

# ---- 语音本地端点（input.conf「语音本地端点/语音本地超时毫秒」两键，2026-12-24
#      主人令「参考逐键重排设置」对齐轮；server 转写臂每轮现读=保存即生效
#      不须重启，master 7db8170 顺带修启动期快照旧缺陷）----
$Script:AsrDefaultUrl = "http://127.0.0.1:9081"

function Get-AsrEndpointBase {
    # conf「语音本地端点」（首个非空命中，server scan_local_asr 同款）→ 缺省
    # http://127.0.0.1:9081。env LINGXI_VOICE_ASR_SERVER_URL 是 win 前端拉
    # server 时的进程环境，编辑器读不到可靠值，不做二级回落——缺省值即前端
    # 固定注入的那个（ime_lingxi.py _server_env setdefault）。
    $v = Read-InputKey -Keys @("语音本地端点", "voice_local_asr_url")
    if ($v -ne "") { return $v }
    return $Script:AsrDefaultUrl
}

function Get-WhisperStatus([string]$base, [int]$port) {
    # 语音本地 :port 只读状态（Get-LlamaStatus 同款骨架；whisper-server 无
    # /v1/models——whisper.cpp 1.9.5 路由仅 / /inference /load /health——只探
    # /health；PID=whisper-server 进程按命令行 --port 对号，多实例各归各位，
    # 无 --port=whisper.cpp 缺省 8080 对不上号=空宁缺毋张冠李戴〔Linux
    # whisper_status 同款〕；无本机进程而端口在听=监听者名→隧道/远端可辨。
    # model=同进程命令行 -m/--model 捕获〔2026-12-24 晚令「本地模型按端口自行
    # 检测」的数据源；引号路径优先，无 -m=空=上层显「无法自检」〕。
    # 此件不碰进程；whisper 启停归脚本/IME=不夺权）
    $res = @{ running = $false; pid = ""; url = $base; listener = ""; model = "" }
    try {
        $r = Invoke-WebRequest -Uri "$base/health" -UseBasicParsing -TimeoutSec 2
        $res.running = ($r.StatusCode -eq 200)
    } catch { return $res }
    try {
        $mine = @(Get-CimInstance Win32_Process -Filter "Name='whisper-server.exe'" |
                  Where-Object {
                      $cl = [string]$_.CommandLine
                      if ($cl -match '--port[= ]([0-9]+)') { return ([int]$Matches[1]) -eq $port }
                      return ($port -eq 8080)
                  })
        if ($mine.Count -gt 0) {
            $res.pid = (@($mine | ForEach-Object { "$($_.ProcessId)" }) -join "/")
            foreach ($p0 in $mine) {
                $cl0 = [string]$p0.CommandLine
                if ($cl0 -match '(-m|--model)[= ]"([^"]+)"') { $res.model = $Matches[2]; break }
                if ($cl0 -match '(-m|--model)[= ](\S+)') { $res.model = $Matches[2]; break }
            }
        }
    } catch { }
    if ($res.pid -eq "") {
        try {
            $conn = Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction Stop |
                    Select-Object -First 1
            if ($conn) {
                $lp = Get-Process -Id $conn.OwningProcess -ErrorAction SilentlyContinue
                if ($lp) { $res.listener = "$($lp.ProcessName)（PID $($lp.Id)）" }
            }
        } catch { }
    }
    return $res
}

function Resolve-WhisperModel {
    # 当前生效模型路径：voice.json > 默认 large-v3-turbo（env LINGXI_VOICE_ASR_MODEL
    # 属高级用法，编辑器不覆盖它——设了 env 时 voice.json 不生效，状态栏会提示）
    if ($env:LINGXI_VOICE_ASR_MODEL -and (Test-Path $env:LINGXI_VOICE_ASR_MODEL)) {
        return $env:LINGXI_VOICE_ASR_MODEL
    }
    $m = Read-VoiceJson
    if ($m -ne "" -and (Test-Path $m)) { return $m }
    if (Test-Path $Script:WhisperDefaultModel) { return $Script:WhisperDefaultModel }
    return ""
}

function Test-Endpoint([hashtable]$p) {
    # 地址即完整请求路径；用 HttpWebRequest 手工解码（PS5.1 对无 charset 响应按
    # Latin-1 解，中文会乱）
    $uri = ("{0}" -f $p.url).Trim()
    if ($uri -eq "") { return @{ ok = $false; msg = "地址为空" } }
    $body = @{ messages = ,@{ role = "user"; content = "1+1=?只回答数字" }; max_tokens = 16 }
    if ("$($p.model)".Trim() -ne "") { $body.model = "$($p.model)".Trim() }
    if ("$($p.extra)".Trim() -ne "") {
        try { $ex = ConvertTo-HashtableDeep (ConvertFrom-Json $p.extra); foreach ($k in $ex.Keys) { $body[$k] = $ex[$k] } }
        catch { return @{ ok = $false; msg = "extra 不是合法 JSON：$($p.extra)" } }
    }
    $json = ConvertTo-Json $body -Depth 8
    try {
        $req = [System.Net.HttpWebRequest]::Create($uri)
        $req.Method = "POST"
        $req.ContentType = "application/json"
        $req.Timeout = 20000
        $req.ReadWriteTimeout = 20000
        if ("$($p.key)".Trim() -ne "") { $req.Headers.Add("Authorization", "Bearer " + $p.key.Trim()) }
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

# ---- 本地进程探活/拉起件已全撤（2026-12-24 晚令「本地模型按端口自行检测」
#      随下拉一并删除 whisper 族 Get-WhisperRunning/Wait-WhisperReady/
#      Stop/Start-WhisperServer；llama 族更早随本地模型卡撤除）：编辑器从此
#      零本地进程控制，状态只读走 Get-LlamaStatus/Get-WhisperStatus，拉起/
#      自启归脚本与 IME〔勿重提〕）----

if ($TestLocal) {
    # 端点走 local-llm.conf（页1 同源）；模型取清单现值（留空=请求体不带 model）
    $tBase = Get-LlamaBaseUrl
    $tUrl = if ($TestUrl) { $TestUrl } else { "$tBase/v1/chat/completions" }
    $p = @{ url = $tUrl; model = ([string](Read-LocalLlmConf).model).Trim(); key = ""; extra = "" }
    $res = Test-Endpoint $p
    if ($res.ok) { Write-Host "TestLocal: PASS —— $($res.msg)"; exit 0 }
    Write-Host "TestLocal: FAIL —— $($res.msg)"; exit 1
}

if ($SelfTest) {
    # 无 UI 自检：旧格式清单重建+同名平台合并 → 清单回读（角色字段）→ 双链生成
    # → 角色清空修剪 → Move-Sel → voice.json 无 BOM。全走临时文件。
    $tmpL = Join-Path $env:TEMP "lingxi-st-llm.conf"
    $tmpA = Join-Path $env:TEMP "lingxi-st-asr.conf"
    $tmpR = Join-Path $env:TEMP "lingxi-st-reg.conf"
    foreach ($f in @($tmpL, $tmpA, $tmpR)) { if (Test-Path $f) { Remove-Item $f -Force } }
    Save-ConfFile $tmpL @(
        @{ name = "MiMo"; url = "https://a/x"; model = "chat-m"; key = "ka"; timeout = "10000"; extra = '{"e":1}' },
        @{ name = "B"; url = "https://b/x"; model = "mb"; key = "kb"; timeout = ""; extra = "" }
    ) @("# test")
    Save-ConfFile $tmpA @(
        @{ name = "MiMo"; url = "https://a/x"; model = "asr-m"; key = "ka"; timeout = "6000"; extra = "" }
    ) @("# test")
    $Script:LlmChainPath = $tmpL
    $Script:AsrChainPath = $tmpA
    $Script:RegistryPath = $tmpR
    Save-ConfFile $tmpR @(
        @{ name = "MiMo"; type = "整理"; url = "https://old/x"; model = "old"; key = "k"; timeout = "1"; extra = "" },
        @{ name = "MiMo"; type = "识别"; url = "https://old/x"; model = "old"; key = "k"; timeout = "1"; extra = "" }
    ) @("# old format")
    Load-All
    $ok = ($Script:Registry.Count -eq 2) -and
          ($Script:Registry[0].name -eq "MiMo") -and ($Script:Registry[0].llm_model -eq "chat-m") -and
          ($Script:Registry[0].asr_model -eq "asr-m") -and ($Script:Registry[0].asr_timeout -eq "6000") -and
          ($Script:Registry[0].llm_timeout -eq "10000") -and
          ($Script:Registry[1].name -eq "B") -and ($Script:Registry[1].llm_model -eq "mb") -and
          ($Script:SelLlm.Count -eq 2) -and ($Script:SelAsr.Count -eq 1) -and
          ($Script:Registry[0].url -eq "https://a/x")
    $reg2 = Read-ConfFile $tmpR
    $ok = $ok -and ($reg2.Count -eq 2) -and ($reg2[0].llm_model -eq "chat-m") -and
                   ($reg2[0].asr_model -eq "asr-m") -and ($reg2[0].key -eq "ka")
    [void]$Script:SelAsr.Add("B")   # B 无识别模型 → 应被修剪
    $warn = Prune-Sel
    $ok = $ok -and ($warn.Count -eq 1) -and ($Script:SelAsr.Count -eq 1)
    # 「云端模型」增加候选口径（2026-12-24 晚令弹菜单数据源 Get-ChainCandidates，
    # 同日晚整理卡同构化=双角色）：候选=带对应角色模型、未勾入。现 SelAsr=[MiMo]、
    # B 无识别模型 → 识别候选空；SelLlm=[MiMo,DeepSeek] 都带整理模型 → 整理候选
    # 亦空；C 加双角色模型后应成为两侧唯一候选（C 不在勾选集合，不影响后续链生成）
    $ok = $ok -and ((Get-ChainCandidates "asr").Count -eq 0) -and
                   ((Get-ChainCandidates "llm").Count -eq 0)
    $rC = New-PlatformRow
    $rC.name = "C"; $rC.asr_model = "asr-c"; $rC.llm_model = "llm-c"
    $regSaved = $Script:Registry          # Registry=定长数组，换探针数组再还原
    $Script:Registry = @($regSaved) + @($rC)
    $candsA = Get-ChainCandidates "asr"
    $candsL = Get-ChainCandidates "llm"
    $Script:Registry = $regSaved
    $ok = $ok -and ($candsA.Count -eq 1) -and ($candsA[0] -eq "C") -and
                   ($candsL.Count -eq 1) -and ($candsL[0] -eq "C")
    $crows = @()
    foreach ($nm in $Script:SelLlm) { $p = Find-Platform $nm; if ($p -and (Has-LlmRole $p)) {
        $crows += @{ name = $p.name; url = $p.url; model = $p.llm_model; key = $p.key; timeout = $p.llm_timeout; extra = $p.extra } } }
    Save-ConfFile $tmpL $crows $LlmChainHeaderLines
    $llm2 = Read-ConfFile $tmpL
    $ok = $ok -and ($llm2.Count -eq 2) -and ($llm2[0].model -eq "chat-m") -and ($llm2[0].extra -eq '{"e":1}') -and
                   ([string]$llm2[0].llm_model -eq "")
    $arows = @()
    foreach ($nm in $Script:SelAsr) { $p = Find-Platform $nm; if ($p -and (Has-AsrRole $p)) {
        $arows += @{ name = $p.name; url = $p.url; model = $p.asr_model; key = $p.key; timeout = $p.asr_timeout; extra = "" } } }
    Save-ConfFile $tmpA $arows $AsrChainHeaderLines
    $asr2 = Read-ConfFile $tmpA
    $ok = $ok -and ($asr2.Count -eq 1) -and ($asr2[0].model -eq "asr-m") -and ($asr2[0].timeout -eq "6000") -and
                   ("$($asr2[0].extra)".Trim() -eq "")
    $Script:Registry[0].llm_model = ""
    $warn2 = Prune-Sel
    $ok = $ok -and ($warn2.Count -eq 1) -and ($Script:SelLlm.Count -eq 1) -and ($Script:SelLlm[0] -eq "B")
    Move-Sel $Script:SelLlm 0 0
    $tmpV = Join-Path $env:TEMP "lingxi-voice-selftest.json"
    $Script:VoiceJsonPath = $tmpV
    Write-VoiceJson "C:\models\ggml-test.bin"
    $back2 = Read-VoiceJson
    $rawV = [System.IO.File]::ReadAllBytes($tmpV)
    $noBom = ($rawV.Length -lt 3 -or $rawV[0] -ne 0xEF -or $rawV[1] -ne 0xBB -or $rawV[2] -ne 0xBF)
    $ok = $ok -and ($back2 -eq "C:\models\ggml-test.bin") -and $noBom
    # input.conf「语音编辑窗」读写回路（2026-12-24 上屏方式开关）：BOM/无 BOM
    # 与 CRLF/LF 变体、原位替换、别名替换、同键多行、注释行与其余行保留
    $tmpI = Join-Path $env:TEMP "lingxi-st-input.conf"
    $origInput = $Script:InputConfPath
    $utf8BomEnc = New-Object System.Text.UTF8Encoding($true)
    foreach ($encI in @($utf8NoBomEnc, $utf8BomEnc)) {
        foreach ($nlI in @("`r`n", "`n")) {
            [System.IO.File]::WriteAllText($tmpI,
                ("# 头注释{0}方案 = 全拼{0}语音编辑窗 = 0{0}" -f $nlI), $encI)
            $Script:InputConfPath = $tmpI
            $ok = $ok -and ((Read-VoiceEditorConf) -eq $false)
            Write-VoiceEditorConf $true
            $ok = $ok -and ((Read-VoiceEditorConf) -eq $true)
            $rawI = [System.IO.File]::ReadAllText($tmpI, $encI)
            $ok = $ok -and ($rawI.Contains("# 头注释")) -and
                  ($rawI.Contains("方案 = 全拼")) -and (-not $rawI.Contains("语音编辑窗 = 0"))
            Write-VoiceEditorConf $false
            $ok = $ok -and ((Read-VoiceEditorConf) -eq $false)
        }
    }
    # 别名键原位替换 + 同键多行收敛 + 无该行文件追加 + 缺失文件新建
    [System.IO.File]::WriteAllText($tmpI, "voice_editor = on`n", $utf8NoBomEnc)
    $ok = $ok -and ((Read-VoiceEditorConf) -eq $true)
    Write-VoiceEditorConf $false
    $ok = $ok -and ((Read-VoiceEditorConf) -eq $false)
    [System.IO.File]::WriteAllText($tmpI, "语音编辑窗 = 0`n语音编辑窗 = 1`n", $utf8NoBomEnc)
    Write-VoiceEditorConf $false
    $ok = $ok -and ((Read-VoiceEditorConf) -eq $false)
    $cnt = ([regex]::Matches([System.IO.File]::ReadAllText($tmpI), "语音编辑窗 =")).Count
    $ok = $ok -and ($cnt -eq 1)
    [System.IO.File]::WriteAllText($tmpI, "# 只有注释`r`n", $utf8NoBomEnc)
    Write-VoiceEditorConf $true
    $ok = $ok -and ((Read-VoiceEditorConf) -eq $true) -and
          (([System.IO.File]::ReadAllText($tmpI)).Contains("# 只有注释"))
    Remove-Item $tmpI -Force -ErrorAction SilentlyContinue
    $Script:InputConfPath = (Join-Path $env:TEMP "lingxi-st-nonexist-input.conf")
    if (Test-Path $Script:InputConfPath) { Remove-Item $Script:InputConfPath -Force }
    Write-VoiceEditorConf $true
    $ok = $ok -and ((Read-VoiceEditorConf) -eq $true)   # 新建文件含键=1
    Remove-Item $Script:InputConfPath -Force -ErrorAction SilentlyContinue
    $Script:InputConfPath = $origInput
    # input.conf 单键读写泛化（2026-12-24 语音本地端点轮；server scan_local_asr
    # 同语义）：缺文件读空/建新带头、首个非空生效、别名行原位替换收敛中文键、
    # 同键多行收敛为一、其余行保留、空值写入、Normalize-AsrTimeout 三态
    $tmpK = Join-Path $env:TEMP "lingxi-st-inputkey.conf"
    $origInput2 = $Script:InputConfPath
    $Script:InputConfPath = $tmpK
    if (Test-Path $tmpK) { Remove-Item $tmpK -Force }
    $okK = ((Read-InputKey -Keys @("语音本地端点", "voice_local_asr_url")) -eq "")
    Write-InputKey -Key "语音本地端点" -Aliases @("voice_local_asr_url") `
        -Comment "本地识别 whisper-server 基址（缺省 http://127.0.0.1:9081）" `
        -Value "http://127.0.0.1:19081" `
        -NewFileLines @("# 灵犀输入法配置（win 前端与 server 共读）")
    $rawK = [System.IO.File]::ReadAllText($tmpK)
    $okK = $okK -and
           ((Read-InputKey -Keys @("语音本地端点", "voice_local_asr_url")) -eq "http://127.0.0.1:19081") -and
           $rawK.Contains("# 灵犀输入法配置（win 前端与 server 共读）") -and
           $rawK.Contains("# 本地识别 whisper-server 基址（缺省 http://127.0.0.1:9081）")
    [System.IO.File]::WriteAllText($tmpK,
        ("voice_local_asr_url = http://127.0.0.1:29081{0}语音本地端点 = http://127.0.0.1:39081{0}语音编辑窗 = 1{0}" -f "`r`n"),
        $utf8NoBomEnc)
    Write-InputKey -Key "语音本地端点" -Aliases @("voice_local_asr_url") `
        -Comment "" -Value "http://127.0.0.1:19081" `
        -NewFileLines @("# 灵犀输入法配置（win 前端与 server 共读）")
    $rawK = [System.IO.File]::ReadAllText($tmpK)
    $okK = $okK -and
           ((Read-InputKey -Keys @("语音本地端点", "voice_local_asr_url")) -eq "http://127.0.0.1:19081") -and
           (([regex]::Matches($rawK, "voice_local_asr_url|语音本地端点 =")).Count -eq 1) -and
           (-not $rawK.Contains("voice_local_asr_url")) -and
           $rawK.Contains("语音编辑窗 = 1")
    Write-InputKey -Key "语音本地超时毫秒" -Aliases @("voice_local_asr_timeout_ms") `
        -Comment "本地转写单次超时档位（毫秒）；0=服务端默认 25000" -Value "3000" `
        -NewFileLines @()
    $okK = $okK -and
           ((Read-InputKey -Keys @("语音本地超时毫秒", "voice_local_asr_timeout_ms")) -eq "3000") -and
           ((Read-InputKey -Keys @("语音本地端点", "voice_local_asr_url")) -eq "http://127.0.0.1:19081")
    Write-InputKey -Key "语音本地超时毫秒" -Aliases @("voice_local_asr_timeout_ms") `
        -Comment "" -Value "" `
        -NewFileLines @()
    $okK = $okK -and
           ((Read-InputKey -Keys @("语音本地超时毫秒", "voice_local_asr_timeout_ms")) -eq "") -and
           ((Read-InputKey -Keys @("语音本地端点", "voice_local_asr_url")) -eq "http://127.0.0.1:19081")
    $an0 = Normalize-AsrTimeout "0"; $anE = Normalize-AsrTimeout ""
    $okK = $okK -and ($null -ne $an0) -and ($an0.display -eq "0") -and
           ($null -ne $anE) -and ($anE.display -eq "0") -and
           ($null -eq (Normalize-AsrTimeout "abc")) -and
           ($null -eq (Normalize-AsrTimeout "-5")) -and
           ((Normalize-AsrTimeout "130000").display -eq "120000") -and
           ((Normalize-AsrTimeout "3000").display -eq "3000")
    Remove-Item $tmpK -Force -ErrorAction SilentlyContinue
    $Script:InputConfPath = $origInput2
    $ok = $ok -and $okK
    # ---- 平台模板（2026-12-24 主人拍板三平台内置；对齐 Linux test_lxconf TestPresets）----
    $prRows = New-Object System.Collections.ArrayList
    $prLlm = New-Object System.Collections.ArrayList
    $prAsr = New-Object System.Collections.ArrayList
    # ① 新建入链：字段=模板固定值，按勾选入两链
    $r1 = Invoke-PresetApply $prRows $prLlm $prAsr "MiMo Coding Plan" "sk-1" $true $true
    $okP = $r1.created -and
           ($r1.row.url -eq "https://token-plan-cn.xiaomimimo.com/v1/chat/completions") -and
           ($r1.row.llm_model -eq "mimo-v2.6-flash") -and ($r1.row.llm_timeout -eq "10000") -and
           ($r1.row.asr_model -eq "mimo-v2.5-asr") -and ($r1.row.asr_timeout -eq "25000") -and
           ($r1.row.extra -eq '{"thinking":{"type":"disabled"}}') -and
           ($prLlm.Count -eq 1) -and ($prAsr.Count -eq 1)
    # ② 同名吸附：参数回模板、key 留空保留现值、勾选保留不重复
    $prRows[0].url = "https://wrong/x"; $prRows[0].extra = ""
    $r2 = Invoke-PresetApply $prRows $prLlm $prAsr "MiMo Coding Plan" "" $false $false
    $okP = $okP -and (-not $r2.created) -and
           ($prRows[0].url -eq "https://token-plan-cn.xiaomimimo.com/v1/chat/completions") -and
           ($prRows[0].extra -eq '{"thinking":{"type":"disabled"}}') -and
           ($prRows[0].key -eq "sk-1") -and ($prLlm.Count -eq 1) -and ($prAsr.Count -eq 1) -and
           ($r2.msg -like "*key 未改动*")
    # ③ 换 key 补勾：key 有输入才覆盖；移出后按需补勾
    [void]$prAsr.Remove("MiMo Coding Plan")
    $r3 = Invoke-PresetApply $prRows $prLlm $prAsr "MiMo Coding Plan" "sk-2" $false $true
    $okP = $okP -and (-not $r3.created) -and ($prRows[0].key -eq "sk-2") -and
           ($prAsr.Count -eq 1) -and ($r3.msg -like "*补勾*") -and ($r3.msg -like "*key 已更新*")
    # ④ 空白平台=原直加行为：唯一命名 新平台/新平台2，join 无效不进链
    $r4 = Invoke-PresetApply $prRows $prLlm $prAsr "空白平台" "" $true $true
    $r5 = Invoke-PresetApply $prRows $prLlm $prAsr "空白平台" "" $true $true
    $okP = $okP -and $r4.created -and $r5.created -and ($r4.row.name -eq "新平台") -and
           ($r5.row.name -eq "新平台2") -and ($prRows.Count -eq 3) -and
           ("$($r4.row.url)".Trim() -eq "") -and ($prLlm.Count -eq 1)
    # ⑤ 三模板落两链端到端：GLM/DeepSeek 无识别角色 → 勾识别链无效
    $r6 = Invoke-PresetApply $prRows $prLlm $prAsr "GLM Coding Plan" "sk-g" $true $true
    $r7 = Invoke-PresetApply $prRows $prLlm $prAsr "DeepSeek" "sk-d" $true $true
    $okP = $okP -and $r6.created -and $r7.created -and ($prLlm.Count -eq 3) -and
           ($prAsr.Count -eq 1) -and ($prRows.Count -eq 5) -and
           ($prRows[3].llm_model -eq "glm-5.3-flash") -and ($prRows[4].llm_model -eq "deepseek-flash") -and
           ("$($prRows[3].asr_model)".Trim() -eq "") -and ((Get-PresetNames).Count -eq 3)
    $ok = $ok -and $okP
    # ---- 页1 本地端点（local-llm.conf 首节；12-24 对齐 Linux 逐键重排页）----
    $tmpLL = Join-Path $env:TEMP "lingxi-st-local-llm.conf"
    if (Test-Path $tmpLL) { Remove-Item $tmpLL, "$tmpLL.bak" -Force -ErrorAction SilentlyContinue }
    $origLL = $Script:LocalLlmPath
    $Script:LocalLlmPath = $tmpLL
    # 缺文件 → 缺省端点（read_local_llm 同款）+ 超时口径三态（0=留空/超界 clamp/非数字无效）
    $llc = Read-LocalLlmConf
    $okL = (($llc.url).Trim() -eq "http://127.0.0.1:8080") -and
           (([string]$llc.model).Trim() -eq "") -and (([string]$llc.timeout).Trim() -eq "")
    $n1 = Normalize-RerankTimeout "1200"
    $n0 = Normalize-RerankTimeout "0"
    $okL = $okL -and ($null -ne $n1) -and ($n1.conf -eq "1200") -and
           ($null -ne $n0) -and ($n0.conf -eq "") -and ($n0.display -eq "0") -and
           ($null -eq (Normalize-RerankTimeout "abc")) -and
           ($null -eq (Normalize-RerankTimeout "-5")) -and
           ((Normalize-RerankTimeout "70000").conf -eq "60000")
    # 写三字段 → 回读（缺省头生成；模型/超时落行）
    Write-LocalLlmConf "http://127.0.0.1:8080" "qwen-local" "1200"
    $llc = Read-LocalLlmConf
    $rawLL = [System.IO.File]::ReadAllText($tmpLL)
    $okL = $okL -and (($llc.url).Trim() -eq "http://127.0.0.1:8080") -and ($llc.model -eq "qwen-local") -and
           ($llc.timeout -eq "1200") -and $rawLL.Contains("模型 = qwen-local") -and
           $rawLL.Contains("超时 = 1200") -and $rawLL.Contains("# 灵犀逐键重排本地端点")
    # 手写头注释 + 其余节保留；清空模型/超时=行消失（test_lxconf 同款断言）
    [System.IO.File]::WriteAllText($tmpLL,
        "# 主人手写头注释`n[本地重排]`n名称 = 本地重排`n地址 = http://127.0.0.1:8080`n模型 = qwen-local`n超时 = 1200`n`n[备用]`n名称 = 备用`n地址 = http://10.0.0.8:8080`n模型 = spare`n",
        $utf8NoBomEnc)
    Write-LocalLlmConf "http://127.0.0.1:8081" "" ""
    $llc = Read-LocalLlmConf
    $rawLL = [System.IO.File]::ReadAllText($tmpLL)
    $okL = $okL -and (($llc.url).Trim() -eq "http://127.0.0.1:8081") -and
           (([string]$llc.model).Trim() -eq "") -and (([string]$llc.timeout).Trim() -eq "") -and
           $rawLL.Contains("# 主人手写头注释") -and $rawLL.Contains("[备用]") -and
           $rawLL.Contains("模型 = spare") -and (-not $rawLL.Contains("模型 = qwen-local")) -and
           (-not $rawLL.Contains("超时 =")) -and (Test-Path "$tmpLL.bak")
    Remove-Item $tmpLL, "$tmpLL.bak" -Force -ErrorAction SilentlyContinue
    $Script:LocalLlmPath = $origLL
    $ok = $ok -and $okL
    foreach ($f in @($tmpL, $tmpA, $tmpR, $tmpV)) { if (Test-Path $f) { Remove-Item $f -Force } }
    if ($ok) { Write-Host "SelfTest: PASS（重建合并 + 回读 + 双链生成 + 修剪 + 增加模型候选〔识别/整理〕 + voice.json + input.conf 上屏开关/单键读写 + 平台模板 + 本地端点）"; exit 0 }
    Write-Host "SelfTest: FAIL"; exit 1
}

# ---------------- GUI：WPF（Win11 深色卡片风；设备无关像素，DPI 由系统处理，
# 不再有任何手动坐标缩放——WinForms 三轮裁切史就此终结）----------------
Add-Type -AssemblyName PresentationFramework
Add-Type -AssemblyName PresentationCore
Add-Type -AssemblyName WindowsBase
$dwmSig = @'
[DllImport("dwmapi.dll")] public static extern int DwmSetWindowAttribute(System.IntPtr hwnd, uint attr, ref int val, int size);
'@
Add-Type -MemberDefinition $dwmSig -Name Dwm -Namespace Win32 -PassThru | Out-Null

$Script:VoiceEditorSyncing = $false
# 云端链卡片索引（2026-12-24 晚令卡化轮：$Script:ChainCards[role] = 卡对象数组，
# ProbeDlg/AutoSaveTest 断言用；旧 KeepSel 按名回选与 ComboSyncing 随列表撤除）
$Script:ChainCards = @{ asr = @(); llm = @() }
$Script:Rows = New-Object System.Collections.ObjectModel.ObservableCollection[object]

$xamlStr = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="灵犀输入法配置（改动即自动保存 · 保存即生效）"
        Width="1040" Height="800" MinWidth="960" MinHeight="700"
        WindowStartupLocation="CenterScreen" Background="#202020"
        FontFamily="Segoe UI Variable Text, Microsoft YaHei UI" FontSize="14">
  <Window.Resources>
    <SolidColorBrush x:Key="Card" Color="#2b2b2b"/>
    <SolidColorBrush x:Key="CardBorder" Color="#3a3a3a"/>
    <SolidColorBrush x:Key="Fg" Color="#f2f2f2"/>
    <SolidColorBrush x:Key="Sub" Color="#9d9d9d"/>
    <SolidColorBrush x:Key="Accent" Color="#4cc2ff"/>
    <SolidColorBrush x:Key="Input" Color="#2d2d2d"/>
    <SolidColorBrush x:Key="InputBorder" Color="#4a4a4a"/>
    <SolidColorBrush x:Key="Hover" Color="#353535"/>
    <SolidColorBrush x:Key="Line" Color="#383838"/>

    <Style x:Key="CardBox" TargetType="Border">
      <Setter Property="Background" Value="{StaticResource Card}"/>
      <Setter Property="BorderBrush" Value="{StaticResource CardBorder}"/>
      <Setter Property="BorderThickness" Value="1"/>
      <Setter Property="CornerRadius" Value="6"/>
      <Setter Property="Padding" Value="16"/>
      <Setter Property="Margin" Value="0,0,0,12"/>
    </Style>
    <Style x:Key="CardTitle" TargetType="TextBlock">
      <Setter Property="FontSize" Value="15"/>
      <Setter Property="FontWeight" Value="SemiBold"/>
      <Setter Property="Margin" Value="0,0,0,12"/>
    </Style>
    <Style x:Key="SubText" TargetType="TextBlock">
      <Setter Property="Foreground" Value="{StaticResource Sub}"/>
      <Setter Property="FontSize" Value="12.5"/>
      <Setter Property="TextWrapping" Value="Wrap"/>
    </Style>

    <Style TargetType="Button">
      <Setter Property="Background" Value="{StaticResource Input}"/>
      <Setter Property="Foreground" Value="{StaticResource Fg}"/>
      <Setter Property="BorderBrush" Value="{StaticResource InputBorder}"/>
      <Setter Property="FontSize" Value="13"/>
      <Setter Property="Padding" Value="14,6"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="VerticalAlignment" Value="Center"/>
      <Setter Property="Template">
        <Setter.Value>
          <ControlTemplate TargetType="Button">
            <Border x:Name="bd" Background="{TemplateBinding Background}" BorderBrush="{TemplateBinding BorderBrush}"
                    BorderThickness="1" CornerRadius="4">
              <ContentPresenter Margin="{TemplateBinding Padding}" HorizontalAlignment="Center" VerticalAlignment="Center"/>
            </Border>
            <ControlTemplate.Triggers>
              <Trigger Property="IsMouseOver" Value="True">
                <Setter TargetName="bd" Property="Background" Value="{StaticResource Hover}"/>
              </Trigger>
              <Trigger Property="IsPressed" Value="True">
                <Setter TargetName="bd" Property="Background" Value="#262626"/>
              </Trigger>
              <Trigger Property="IsEnabled" Value="False">
                <Setter Property="Opacity" Value="0.4"/>
              </Trigger>
            </ControlTemplate.Triggers>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
    </Style>

    <Style TargetType="TextBox">
      <Setter Property="Background" Value="{StaticResource Input}"/>
      <Setter Property="Foreground" Value="{StaticResource Fg}"/>
      <Setter Property="BorderBrush" Value="{StaticResource InputBorder}"/>
      <Setter Property="CaretBrush" Value="{StaticResource Fg}"/>
      <Setter Property="Padding" Value="8,5"/>
      <Setter Property="FontSize" Value="13"/>
      <Setter Property="VerticalContentAlignment" Value="Center"/>
    </Style>

    <Style TargetType="ComboBox">
      <Setter Property="Foreground" Value="{StaticResource Fg}"/>
      <Setter Property="FontSize" Value="13"/>
      <Setter Property="VerticalAlignment" Value="Center"/>
      <Setter Property="ItemContainerStyle">
        <Setter.Value>
          <Style TargetType="ComboBoxItem">
            <Setter Property="Foreground" Value="{StaticResource Fg}"/>
            <Setter Property="Padding" Value="10,6"/>
            <Setter Property="Template">
              <Setter.Value>
                <ControlTemplate TargetType="ComboBoxItem">
                  <Border x:Name="bd" Background="Transparent" Padding="{TemplateBinding Padding}">
                    <ContentPresenter/>
                  </Border>
                  <ControlTemplate.Triggers>
                    <Trigger Property="IsMouseOver" Value="True">
                      <Setter TargetName="bd" Property="Background" Value="{StaticResource Hover}"/>
                    </Trigger>
                    <Trigger Property="IsSelected" Value="True">
                      <Setter TargetName="bd" Property="Background" Value="#3a3a3a"/>
                    </Trigger>
                  </ControlTemplate.Triggers>
                </ControlTemplate>
              </Setter.Value>
            </Setter>
          </Style>
        </Setter.Value>
      </Setter>
      <Setter Property="Template">
        <Setter.Value>
          <ControlTemplate TargetType="ComboBox">
            <Grid>
              <ToggleButton x:Name="ToggleButton" Focusable="False" ClickMode="Press"
                            IsChecked="{Binding IsDropDownOpen, Mode=TwoWay, RelativeSource={RelativeSource TemplatedParent}}">
                <ToggleButton.Template>
                  <ControlTemplate TargetType="ToggleButton">
                    <Border x:Name="bd" Background="{StaticResource Input}" BorderBrush="{StaticResource InputBorder}"
                            BorderThickness="1" CornerRadius="4">
                      <Path HorizontalAlignment="Right" Margin="0,0,10,0" VerticalAlignment="Center"
                            Data="M0,0 L4,4 8,0" Stroke="{StaticResource Sub}" StrokeThickness="1.5"/>
                    </Border>
                    <ControlTemplate.Triggers>
                      <Trigger Property="IsMouseOver" Value="True">
                        <Setter TargetName="bd" Property="Background" Value="{StaticResource Hover}"/>
                      </Trigger>
                    </ControlTemplate.Triggers>
                  </ControlTemplate>
                </ToggleButton.Template>
              </ToggleButton>
              <ContentPresenter Margin="10,5,26,5" IsHitTestVisible="False" VerticalAlignment="Center" HorizontalAlignment="Left"
                                Content="{TemplateBinding SelectionBoxItem}"
                                ContentTemplate="{TemplateBinding SelectionBoxItemTemplate}"
                                ContentTemplateSelector="{TemplateBinding ItemTemplateSelector}"/>
              <Popup IsOpen="{TemplateBinding IsDropDownOpen}" Placement="Bottom" AllowsTransparency="True"
                     Focusable="False" PopupAnimation="Slide">
                <Border Background="{StaticResource Card}" BorderBrush="{StaticResource InputBorder}"
                        BorderThickness="1" CornerRadius="4" Margin="0,4,0,0"
                        MinWidth="{TemplateBinding ActualWidth}" MaxHeight="220">
                  <ScrollViewer VerticalScrollBarVisibility="Auto">
                    <ItemsPresenter KeyboardNavigation.DirectionalNavigation="Contained"/>
                  </ScrollViewer>
                </Border>
              </Popup>
            </Grid>
            <ControlTemplate.Triggers>
              <Trigger Property="IsEnabled" Value="False">
                <Setter Property="Opacity" Value="0.4"/>
              </Trigger>
            </ControlTemplate.Triggers>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
    </Style>

    <!-- ListBox 隐式样式随 2026-12-24 晚令云端链卡化轮撤除（lstAsr/lstCleanup
         改卡片行；ComboBox 样式保留=模板对话框 tpl 仍用） -->

    <Style TargetType="RadioButton">
      <!-- 深色单选（2026-12-24 上屏方式开关）：默认模板黑底下 bullet 不可见 -->
      <Setter Property="Foreground" Value="{StaticResource Fg}"/>
      <Setter Property="FontSize" Value="13"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="Margin" Value="0,6,0,0"/>
      <Setter Property="Template">
        <Setter.Value>
          <ControlTemplate TargetType="RadioButton">
            <StackPanel Orientation="Horizontal" Background="Transparent">
              <Ellipse x:Name="ring" Width="15" Height="15" Margin="0,0,8,0"
                       Stroke="{StaticResource InputBorder}" StrokeThickness="1"
                       Fill="{StaticResource Input}" VerticalAlignment="Center"/>
              <ContentPresenter VerticalAlignment="Center"/>
            </StackPanel>
            <ControlTemplate.Triggers>
              <Trigger Property="IsChecked" Value="True">
                <Setter TargetName="ring" Property="Fill" Value="{StaticResource Accent}"/>
                <Setter TargetName="ring" Property="Stroke" Value="{StaticResource Accent}"/>
              </Trigger>
              <Trigger Property="IsMouseOver" Value="True">
                <Setter TargetName="ring" Property="Stroke" Value="{StaticResource Sub}"/>
              </Trigger>
            </ControlTemplate.Triggers>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
    </Style>

    <Style TargetType="TabControl">
      <Setter Property="Background" Value="Transparent"/>
      <Setter Property="BorderThickness" Value="0"/>
    </Style>

    <!-- 深色滚动条（2026-12-25 主人令「设置页右侧滚动条白色与 UI 不搭」）：
         隐式样式全窗生效（三页 ScrollViewer + ComboBox 弹层），无箭头扁平轨道，
         thumb 取 InputBorder 同色系，悬停/拖动渐亮；横向档兜底（本应用无横向滚动） -->
    <Style TargetType="ScrollBar">
      <Setter Property="Background" Value="Transparent"/>
      <Setter Property="Width" Value="10"/>
      <Setter Property="MinWidth" Value="10"/>
      <Setter Property="Template">
        <Setter.Value>
          <ControlTemplate TargetType="ScrollBar">
            <Grid Background="Transparent">
              <Track x:Name="PART_Track" IsDirectionReversed="True">
                <Track.DecreaseRepeatButton>
                  <RepeatButton Command="ScrollBar.PageUpCommand" Opacity="0" Focusable="False"/>
                </Track.DecreaseRepeatButton>
                <Track.IncreaseRepeatButton>
                  <RepeatButton Command="ScrollBar.PageDownCommand" Opacity="0" Focusable="False"/>
                </Track.IncreaseRepeatButton>
                <Track.Thumb>
                  <Thumb>
                    <Thumb.Template>
                      <ControlTemplate TargetType="Thumb">
                        <Border x:Name="th" Background="#4a4a4a" CornerRadius="4" Margin="2,0"/>
                        <ControlTemplate.Triggers>
                          <Trigger Property="IsMouseOver" Value="True">
                            <Setter TargetName="th" Property="Background" Value="#6b6b6b"/>
                          </Trigger>
                          <Trigger Property="IsDragging" Value="True">
                            <Setter TargetName="th" Property="Background" Value="#9d9d9d"/>
                          </Trigger>
                        </ControlTemplate.Triggers>
                      </ControlTemplate>
                    </Thumb.Template>
                  </Thumb>
                </Track.Thumb>
              </Track>
            </Grid>
            <ControlTemplate.Triggers>
              <Trigger Property="Orientation" Value="Horizontal">
                <Setter Property="Width" Value="Auto"/>
                <Setter Property="MinWidth" Value="0"/>
                <Setter Property="Height" Value="10"/>
                <Setter Property="MinHeight" Value="10"/>
              </Trigger>
            </ControlTemplate.Triggers>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
    </Style>

    <Style TargetType="TabItem">
      <Setter Property="Foreground" Value="{StaticResource Sub}"/>
      <Setter Property="FontSize" Value="14"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="Template">
        <Setter.Value>
          <ControlTemplate TargetType="TabItem">
            <Border Background="Transparent" Padding="16,10" Margin="0,0,4,0">
              <StackPanel>
                <ContentPresenter ContentSource="Header" x:Name="hdr"/>
                <Rectangle x:Name="ul" Height="3" RadiusX="1.5" RadiusY="1.5" Fill="Transparent" Margin="0,7,0,0"/>
              </StackPanel>
            </Border>
            <ControlTemplate.Triggers>
              <Trigger Property="IsSelected" Value="True">
                <Setter TargetName="ul" Property="Fill" Value="{StaticResource Accent}"/>
                <Setter Property="Foreground" Value="{StaticResource Fg}"/>
              </Trigger>
              <Trigger Property="IsMouseOver" Value="True">
                <Setter Property="Foreground" Value="{StaticResource Fg}"/>
              </Trigger>
            </ControlTemplate.Triggers>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
    </Style>

  </Window.Resources>

  <Grid>
    <Grid.RowDefinitions>
      <RowDefinition Height="*"/>
      <RowDefinition Height="Auto"/>
    </Grid.RowDefinitions>
    <TabControl x:Name="tabs" Grid.Row="0" Margin="10,8,10,0">
      <TabItem Header="逐键重排">
        <ScrollViewer VerticalScrollBarVisibility="Auto">
          <StackPanel Margin="8,10,8,8">

            <Border Style="{StaticResource CardBox}">
              <StackPanel>
                <TextBlock Style="{StaticResource CardTitle}" Text="状态"/>
                <TextBlock Style="{StaticResource SubText}"
                           Text="逐键级仅支持本地模型，云端模型有延迟不达标。"/>
                <TextBlock x:Name="rerankTitle" Margin="0,12,0,0" FontSize="14"
                           FontWeight="SemiBold" Text="本地模型 :8080 · 探测中…"/>
                <TextBlock x:Name="rerankDetail" Style="{StaticResource SubText}" Margin="0,4,0,0"/>
              </StackPanel>
            </Border>

            <Border Style="{StaticResource CardBox}">
              <StackPanel>
                <TextBlock Style="{StaticResource CardTitle}" Text="本地端点"/>
                <Grid Margin="0,14,0,0">
                  <Grid.ColumnDefinitions>
                    <ColumnDefinition Width="150"/>
                    <ColumnDefinition Width="*"/>
                  </Grid.ColumnDefinitions>
                  <Grid.RowDefinitions>
                    <RowDefinition Height="Auto"/>
                    <RowDefinition Height="Auto"/>
                    <RowDefinition Height="Auto"/>
                    <RowDefinition Height="Auto"/>
                  </Grid.RowDefinitions>
                  <TextBlock Grid.Row="0" Grid.Column="0" Text="地址（含端口）" VerticalAlignment="Center" Margin="0,0,12,10"/>
                  <TextBox x:Name="rerankUrl" Grid.Row="0" Grid.Column="1" Margin="0,0,0,10"/>
                  <TextBlock Grid.Row="1" Grid.Column="0" Text="模型（自动识别）" VerticalAlignment="Center" Margin="0,0,12,10"/>
                  <TextBox x:Name="rerankModel" Grid.Row="1" Grid.Column="1" Margin="0,0,0,10" IsReadOnly="True"/>
                  <TextBlock Grid.Row="2" Grid.Column="0" Text="PID（自动识别）" VerticalAlignment="Center" Margin="0,0,12,10"/>
                  <TextBox x:Name="rerankPid" Grid.Row="2" Grid.Column="1" Margin="0,0,0,10" IsReadOnly="True"/>
                  <TextBlock Grid.Row="3" Grid.Column="0" Text="超时（毫秒）" VerticalAlignment="Center" Margin="0,0,12,0"/>
                  <StackPanel Grid.Row="3" Grid.Column="1" Orientation="Horizontal">
                    <!-- Padding=0 覆盖隐式样式 14,6：32dp 小方按钮否则内容区只剩 2px，单字符被裁没 -->
                    <Button x:Name="rerankTimeoutDec" Content="−" Width="32" Padding="0" Margin="0,0,6,0"/>
                    <TextBox x:Name="rerankTimeout" Width="110" HorizontalContentAlignment="Center"/>
                    <Button x:Name="rerankTimeoutInc" Content="＋" Width="32" Padding="0" Margin="6,0,0,0"/>
                  </StackPanel>
                </Grid>
                <TextBlock Style="{StaticResource SubText}" Margin="0,12,0,0"
                           Text="超时 0 = 留空（服务端默认 250ms）。"/>
              </StackPanel>
            </Border>

          </StackPanel>
        </ScrollViewer>
      </TabItem>
      <TabItem Header="语音">
        <ScrollViewer VerticalScrollBarVisibility="Auto">
          <StackPanel Margin="8,10,8,8">

            <Border Style="{StaticResource CardBox}">
              <StackPanel>
                <TextBlock x:Name="asrTitle" Style="{StaticResource CardTitle}"
                           Text="语音识别"/>
                <!-- 云端模型上方分隔线（2026-12-24 晚令「和本地模型上方的线一致」） -->
                <Rectangle x:Name="asrCloudSep" Height="1" Fill="{StaticResource Line}" Margin="0,2,0,0"/>
                <Grid Margin="0,12,0,0">
                  <Grid.ColumnDefinitions>
                    <ColumnDefinition Width="*"/>
                    <ColumnDefinition Width="Auto"/>
                  </Grid.ColumnDefinitions>
                  <TextBlock Grid.Column="0" Text="云端模型" FontSize="14" FontWeight="SemiBold"
                             VerticalAlignment="Center"/>
                  <Button x:Name="btnAsrAddModel" Grid.Column="1" Content="＋ 增加模型"/>
                </Grid>
                <TextBlock Style="{StaticResource SubText}" Margin="0,6,0,0"
                           Text="云端识别链（识别默认走云端；平台需在「模型配置」页填「识别模型」；列表序=兜底顺序，本地开启且失败或录音&gt;60s 时按序启用）"/>
                <!-- 云端链卡片行容器（2026-12-24 晚令卡化轮：行=页3 平台卡同款
                     单行卡，New-ChainCard 构建；旧 lstAsr ListBox+文字钮撤） -->
                <StackPanel x:Name="asrCloudList" Margin="0,8,0,0"/>
                <TextBlock x:Name="asrCloudStatus" Style="{StaticResource SubText}" Margin="0,2,0,0"/>
                <Rectangle Height="1" Fill="{StaticResource Line}" Margin="0,14,0,0"/>
                <TextBlock x:Name="asrLocalTitle" Margin="0,12,0,0" FontSize="14"
                           FontWeight="SemiBold" Cursor="Hand" ToolTip="点击展开 / 折叠本地参数"
                           Text="▸ 本地模型 :9081 · 探测中…"/>
                <!-- 折叠容器：标题行点击开合；未运行/地址无效缺省折叠（Update-AsrLocalStatus） -->
                <StackPanel x:Name="asrLocalRows">
                  <Grid Margin="0,10,0,0">
                    <Grid.ColumnDefinitions>
                      <ColumnDefinition Width="150"/>
                      <ColumnDefinition Width="*"/>
                    </Grid.ColumnDefinitions>
                    <Grid.RowDefinitions>
                      <RowDefinition Height="Auto"/>
                      <RowDefinition Height="Auto"/>
                      <RowDefinition Height="Auto"/>
                      <RowDefinition Height="Auto"/>
                    </Grid.RowDefinitions>
                    <TextBlock Grid.Row="0" Grid.Column="0" Text="地址（含端口）" VerticalAlignment="Center" Margin="0,0,12,10"/>
                    <TextBox x:Name="asrLocalUrl" Grid.Row="0" Grid.Column="1" Width="400" HorizontalAlignment="Left" Margin="0,0,0,10"/>
                    <TextBlock Grid.Row="1" Grid.Column="0" Text="本地模型" VerticalAlignment="Center" Margin="0,0,12,10"/>
                    <TextBox x:Name="asrLocalModel" Grid.Row="1" Grid.Column="1" Width="400" HorizontalAlignment="Left" IsReadOnly="True" Margin="0,0,0,10"/>
                    <TextBlock Grid.Row="2" Grid.Column="0" Text="PID（自动识别）" VerticalAlignment="Center" Margin="0,0,12,10"/>
                    <TextBox x:Name="asrLocalPid" Grid.Row="2" Grid.Column="1" Width="400" HorizontalAlignment="Left" IsReadOnly="True" Margin="0,0,0,10"/>
                    <TextBlock Grid.Row="3" Grid.Column="0" Text="超时（毫秒）" VerticalAlignment="Center" Margin="0,0,12,0"/>
                    <StackPanel Grid.Row="3" Grid.Column="1" Orientation="Horizontal">
                      <!-- Padding=0 覆盖隐式样式 14,6：32dp 小方按钮否则内容区只剩 2px，单字符被裁没（页1 同款） -->
                      <Button x:Name="asrTimeoutDec" Content="−" Width="32" Padding="0" Margin="0,0,6,0"/>
                      <TextBox x:Name="asrLocalTimeout" Width="110" HorizontalContentAlignment="Center"/>
                      <Button x:Name="asrTimeoutInc" Content="＋" Width="32" Padding="0" Margin="6,0,0,0"/>
                    </StackPanel>
                  </Grid>
                  <TextBlock Style="{StaticResource SubText}" Margin="0,12,0,0"
                             Text="缺省 http://127.0.0.1:9081；超时 0 = 服务端默认（25000 毫秒）；server 转写臂每轮现读=保存即生效。"/>
                </StackPanel>
              </StackPanel>
            </Border>

            <Border Style="{StaticResource CardBox}">
              <StackPanel>
                <TextBlock x:Name="cleanupTitle" Style="{StaticResource CardTitle}"
                           Text="语音输入整理（口语转书面）"/>
                <Rectangle x:Name="llmCloudSep" Height="1" Fill="{StaticResource Line}" Margin="0,2,0,0"/>
                <!-- 「云端」由下方级标题交代（识别卡同款骨架，2026-12-24 晚令
                     「整理卡一起改成同款」拍板）：标题行+增加模型钮+卡片行容器 -->
                <Grid Margin="0,12,0,0">
                  <Grid.ColumnDefinitions>
                    <ColumnDefinition Width="*"/>
                    <ColumnDefinition Width="Auto"/>
                  </Grid.ColumnDefinitions>
                  <TextBlock Grid.Column="0" Text="云端模型" FontSize="14" FontWeight="SemiBold"
                             VerticalAlignment="Center"/>
                  <Button x:Name="btnLlmAddModel" Grid.Column="1" Content="＋ 增加模型"/>
                </Grid>
                <TextBlock Style="{StaticResource SubText}" Margin="0,6,0,0"
                           Text="云端整理链（平台需在「模型配置」页填「整理模型」；列表序=兜底顺序，未勾入的平台不参与整理）"/>
                <StackPanel x:Name="llmCloudList" Margin="0,8,0,0"/>
                <TextBlock x:Name="cleanupStatus" Style="{StaticResource SubText}" Margin="0,2,0,0"/>
              </StackPanel>
            </Border>

            <Border Style="{StaticResource CardBox}">
              <StackPanel>
                <TextBlock x:Name="commitTitle" Style="{StaticResource CardTitle}" Text="上屏方式"/>
                <RadioButton x:Name="rbDirect" GroupName="voiceCommit" Content="直接上屏"/>
                <TextBlock Style="{StaticResource SubText}" Margin="23,2,0,0"
                           Text="识别整理完成后立即注入当前输入位置（缺省）。"/>
                <RadioButton x:Name="rbEditor" GroupName="voiceCommit" Content="弹出编辑窗，确认后上屏"/>
                <TextBlock Style="{StaticResource SubText}" Margin="23,2,0,0"
                           Text="识别整理完成后先弹可编辑窗：可改字，Enter 上屏到目标窗 / Esc 取消（调试期推荐）。"/>
              </StackPanel>
            </Border>

          </StackPanel>
        </ScrollViewer>
      </TabItem>
      <TabItem Header="模型配置">
        <ScrollViewer VerticalScrollBarVisibility="Auto">
          <StackPanel Margin="8,10,8,8">

            <Border Style="{StaticResource CardBox}">
              <StackPanel>
                <Grid>
                  <Grid.ColumnDefinitions>
                    <ColumnDefinition Width="*"/>
                    <ColumnDefinition Width="Auto"/>
                  </Grid.ColumnDefinitions>
                  <TextBlock Grid.Column="0" Style="{StaticResource CardTitle}" Margin="0"
                             VerticalAlignment="Center" Text="模型配置"/>
                  <Button x:Name="addBtn" Grid.Column="1" Content="＋ 新增平台"
                          HorizontalAlignment="Right" VerticalAlignment="Center"/>
                </Grid>
                <StackPanel x:Name="platformList" Margin="0,12,0,0"/>
              </StackPanel>
            </Border>

          </StackPanel>
        </ScrollViewer>
      </TabItem>
    </TabControl>
    <Border Grid.Row="1" BorderBrush="{StaticResource Line}" BorderThickness="0,1,0,0" Background="#1b1b1b">
      <TextBlock x:Name="statusText" Margin="14,9" FontSize="12.5" Foreground="{StaticResource Sub}"
                 TextTrimming="CharacterEllipsis"
                 Text="自动保存已开启（改动即存，保存即生效）"/>
    </Border>
  </Grid>
</Window>
'@

$win = [System.Windows.Markup.XamlReader]::Parse($xamlStr)
# 标题栏左上角+任务栏共用「灵」图标（与输入法任务栏按钮同源 icon.ico）；
# 不设则挂 PowerShell 默认图标。目录自带副本，缺文件不碍启动。
# 两层坑（2026-12-21 主人实机指认 + 截图取证）：
# ① WPF Window.Icon 只把小图标送到标题栏，任务栏大图标链路在 powershell
#    宿主下不通（WM_GETICON ICON_BIG 落空 → Explorer 回退 exe 默认图标）
#    ——句柄建好后再补发 ICON_BIG+类图标。
# ④ 尺寸槽坑（2026-12-21 主人截图指认任务栏发糊）：SHDefExtractIcon 的
#    nIconSize 低字=大图、高字=小图，当时写反——16px 塞进大图槽，任务栏
#    200% 要 48-64px 只能把 16px 硬放大，必糊。现弃 SHDefExtractIcon 改
#    LoadImage 按 GetSystemMetrics(SM_CXICON/SM_CXSMICON) 逐槽取帧，尺寸
#    随 DPI 走（200%=64/32），ico 十帧 16-256 正好命中，1:1 零缩放不发虚。
# ② Win11「合并任务栏按钮」下 powershell 宿主窗口归并进 powershell.exe
#    组，组按钮永远用 exe 图标，补发图标也轮不上显示——故给进程设显式
#    AppUserModelID（须在窗显示前），任务栏即独立分组独立按钮。
# ③ 位长坑（同日「点击出不来」真根因）：输入法管道服务是 32 位 python，
#    它拼的 System32\powershell 被 WOW64 重定向成 32 位 PS，而
#    SetClassLongPtrW 是 64 位专属导出——32 位宿主一调用即抛
#    EntryPointNotFound，中断 ShowDialog 窗口连闪都没闪。故类图标按
#    IntPtr.Size 分派双入口（32 位走 SetClassLongW），哪位宿主都活。
$icoPath = Join-Path $PSScriptRoot "icon.ico"
if (Test-Path $icoPath) {
    $win.Icon = [System.Windows.Media.Imaging.BitmapFrame]::Create(
        (New-Object System.Uri($icoPath)))
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class IconFix {
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", EntryPoint = "SetClassLongPtrW")] private static extern IntPtr SetClassLong64(IntPtr hWnd, int nIndex, IntPtr dwNewLong);
    [DllImport("user32.dll", EntryPoint = "SetClassLongW")] private static extern int SetClassLong32(IntPtr hWnd, int nIndex, int dwNewLong);
    public static void SetClassLong(IntPtr hWnd, int nIndex, IntPtr dwNewLong) {
        if (IntPtr.Size == 8) { SetClassLong64(hWnd, nIndex, dwNewLong); }
        else { SetClassLong32(hWnd, nIndex, dwNewLong.ToInt32()); }
    }
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int nIndex);
    [DllImport("user32.dll")] public static extern IntPtr LoadImage(IntPtr hInst, string name, uint type, int cx, int cy, uint fuLoad);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] public static extern int SetCurrentProcessExplicitAppUserModelID(string appID);
}
'@
    # AUMID 必须赶在首窗显示前设，否则分组已定、改不回
    $null = [IconFix]::SetCurrentProcessExplicitAppUserModelID("Lingxi.ConfigEditor")
    $sendIcons = {
        $h = (New-Object System.Windows.Interop.WindowInteropHelper($win)).Handle
        if ($h -eq [IntPtr]::Zero) { return }
        # 尺寸问系统要（随 DPI 缩放）：200% 屏大图 64/小图 32，ico 有整帧，1:1 零缩放
        $cxL = [IconFix]::GetSystemMetrics(11)   # SM_CXICON
        $cxS = [IconFix]::GetSystemMetrics(49)   # SM_CXSMICON
        $hl = [IconFix]::LoadImage([IntPtr]::Zero, $icoPath, 1, $cxL, $cxL, 0x10)   # IMAGE_ICON+LR_LOADFROMFILE
        $hs = [IconFix]::LoadImage([IntPtr]::Zero, $icoPath, 1, $cxS, $cxS, 0x10)
        if ($hl -ne [IntPtr]::Zero) {
            $null = [IconFix]::SendMessage($h, 0x0080, [IntPtr]1, $hl)        # ICON_BIG → 任务栏
            $null = [IconFix]::SetClassLong($h, -14, $hl)                     # GCLP_HICON
        }
        if ($hs -ne [IntPtr]::Zero) {
            $null = [IconFix]::SendMessage($h, 0x0080, [IntPtr]::Zero, $hs)   # ICON_SMALL → 标题栏
            $null = [IconFix]::SetClassLong($h, -34, $hs)                     # GCLP_HICONSM
        }
    }
    $win.Add_SourceInitialized($sendIcons)
    $win.Add_Loaded($sendIcons)
}

$Script:BrOk = [System.Windows.Media.SolidColorBrush][System.Windows.Media.Color]::FromRgb(0x6c,0xcb,0x5f)
$Script:BrErr = [System.Windows.Media.SolidColorBrush][System.Windows.Media.Color]::FromRgb(0xff,0x8a,0x8a)
$Script:BrSub = [System.Windows.Media.SolidColorBrush][System.Windows.Media.Color]::FromRgb(0x9d,0x9d,0x9d)
$Script:BrFg = [System.Windows.Media.SolidColorBrush][System.Windows.Media.Color]::FromRgb(0xf2,0xf2,0xf2)

function Set-Status([string]$msg, [bool]$err) {
    $statusText = $win.FindName("statusText")
    $statusText.Text = $msg
    $statusText.Foreground = $(if ($err) { $Script:BrErr } else { $Script:BrSub })
}

function Collect-RegistryFromRows {
    # 2026-12-24 页3 平台卡化：数据源从 grid.Items 改 $Script:Rows（卡编辑框
    # TextChanged 即回写行对象，保存路径不看 UI）
    $rows = @()
    for ($i = 0; $i -lt $Script:Rows.Count; $i++) {
        $r = $Script:Rows[$i]
        $extraRaw = ([string]$r.extra).Trim()
        if ($extraRaw -ne "") {
            # 非法 JSON 拒绝写盘（server 端宽容忽略，但编辑器不替主人吞错误）
            try { $null = ConvertFrom-Json $extraRaw }
            catch {
                Set-Status "平台「$(([string]$r.name).Trim())」extra 不是合法 JSON，已暂缓保存：$extraRaw" $true
                return $null
            }
        }
        $rows += @{ name = ([string]$r.name).Trim()
                    llm_model = ([string]$r.llm_model).Trim()
                    llm_timeout = ([string]$r.llm_timeout).Trim()
                    asr_model = ([string]$r.asr_model).Trim()
                    asr_timeout = ([string]$r.asr_timeout).Trim()
                    url = ([string]$r.url).Trim()
                    key = ([string]$r.key)
                    extra = $extraRaw }
    }
    return ,$rows
}

function Save-All([string]$why) {
    # 清单落盘 + 按勾选态生成两条服务链 + 界面同步。一条出错不阻塞另一条。
    try {
        if (Test-ExternalEdit $Script:RegistryPath $Script:RegMtime) {
            Set-Status "清单(cloud-models.conf)在外部被修改，已放弃本次覆盖（请关闭编辑器重新打开以加载新值）" $true
            return $false
        }
        $rows = Collect-RegistryFromRows
        if ($null -eq $rows) { return $false }
        $Script:Registry = $rows
        Save-ConfFile $Script:RegistryPath $Script:Registry $RegHeaderLines
        $Script:RegMtime = Get-MtimeUtc $Script:RegistryPath
        $warn = Prune-Sel
        if (Test-ExternalEdit $Script:LlmChainPath $Script:LlmMtime) {
            $warn += "整理链(cloud-llm.conf)在外部被改过，未重生成（重开编辑器加载）"
        } else {
            $crows = @()
            foreach ($nm in $Script:SelLlm) { $p = Find-Platform $nm; if ($p -and (Has-LlmRole $p)) {
                $crows += @{ name = $p.name; url = $p.url; model = $p.llm_model; key = $p.key; timeout = $p.llm_timeout; extra = $p.extra } } }
            Save-ConfFile $Script:LlmChainPath $crows $LlmChainHeaderLines
            $Script:LlmMtime = Get-MtimeUtc $Script:LlmChainPath
        }
        if (Test-ExternalEdit $Script:AsrChainPath $Script:AsrMtime) {
            $warn += "识别链(cloud-asr.conf)在外部被改过，未重生成（重开编辑器加载）"
        } else {
            $arows = @()
            foreach ($nm in $Script:SelAsr) { $p = Find-Platform $nm; if ($p -and (Has-AsrRole $p)) {
                $arows += @{ name = $p.name; url = $p.url; model = $p.asr_model; key = $p.key; timeout = $p.asr_timeout; extra = "" } } }
            Save-ConfFile $Script:AsrChainPath $arows $AsrChainHeaderLines
            $Script:AsrMtime = Get-MtimeUtc $Script:AsrChainPath
        }
        $msg = ("已自动保存 {0}　{1}" -f (Get-Date -Format "HH:mm:ss"), $why)
        if ($warn.Count -gt 0) { $msg += "　⚠ " + ($warn -join "；") }
        Set-Status $msg $false
        Sync-CloudUi
        return $true
    } catch {
        Set-Status ("自动保存失败: {0}" -f $_.Exception.Message) $true
        return $false
    }
}

# ---- 云端链卡片行（2026-12-24 晚令卡化轮：语音页识别/整理两卡「云端模型」链
#      改页3 平台卡同款单行卡——题=平台名 + 灰字副题「识别/整理 模型 · 超时Nms」
#      〔Linux ChainList 同款〕+ 行内 ✕移出/▼下移/▲上移 MDL2 图标钮。度量照抄
#      $PlatformCardXaml；每卡独立 Parse=独立 NameTree。数据层零变化=SelLlm/
#      SelAsr 仍存纯平台名，Save-All 全套语义不动。旧 ListBox 行/候选池/KeepSel
#      按名回选四件随撤）----
$ChainRowXaml = @'
<Border xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Background="#262626" BorderBrush="#3a3a3a" BorderThickness="1"
        CornerRadius="6" Padding="14,10,12,12" Margin="0,0,0,10">
  <Grid>
    <Grid.ColumnDefinitions>
      <ColumnDefinition Width="*"/>
      <ColumnDefinition Width="Auto"/>
    </Grid.ColumnDefinitions>
    <StackPanel Grid.Column="0" VerticalAlignment="Center">
      <TextBlock x:Name="ttl" FontSize="14.5" FontWeight="SemiBold" Foreground="#f2f2f2"
                 TextTrimming="CharacterEllipsis"/>
      <TextBlock x:Name="sub" FontSize="12.5" Foreground="#9d9d9d" Margin="0,3,0,0"
                 TextTrimming="CharacterEllipsis"/>
    </StackPanel>
    <StackPanel Grid.Column="1" Orientation="Horizontal" VerticalAlignment="Center">
      <Button x:Name="bDel" Content="&#xE74D;" FontFamily="Segoe MDL2 Assets" FontSize="12"
              Width="32" Height="26" Padding="0" Margin="0,0,6,0" ToolTip="移出（清单保留）"/>
      <Button x:Name="bDown" Content="&#xE70D;" FontFamily="Segoe MDL2 Assets" FontSize="11"
              Width="32" Height="26" Padding="0" Margin="0,0,6,0" ToolTip="下移"/>
      <Button x:Name="bUp" Content="&#xE70E;" FontFamily="Segoe MDL2 Assets" FontSize="11"
              Width="32" Height="26" Padding="0" ToolTip="上移（链序=兜底顺序）"/>
    </StackPanel>
  </Grid>
</Border>
'@

function Update-ChainCardSubtitle($c) {
    # 题=平台名（空=「(未命名)」）；副题=「{识别|整理} {模型|?}」，超时非空再接
    # 「 · 超时 Nms」（Linux ChainList.refresh 同款格式）
    $spec = $Script:ChainRoles[$c.role]
    $p = Find-Platform ([string]$c.nm)
    $m = if ($p) { ([string]$p.($spec.model)).Trim() } else { "" }
    $to = if ($p) { ([string]$p.($spec.timeout)).Trim() } else { "" }
    $t = ([string]$c.nm).Trim()
    $c.ttl.Text = if ($t -ne "") { $t } else { "(未命名)" }
    $sub = "$($spec.label) " + $(if ($m -ne "") { $m } else { "?" })
    if ($to -ne "") { $sub += " · 超时 ${to}ms" }
    $c.sub.Text = $sub
}

function New-ChainCard([string]$role, [string]$nm) {
    # 构建单行卡：Parse→回填→挂三钮（Tag 携 role/nm/act，处理器只取
    # $args[0].Tag 调脚本级函数——脚本块不捕获函数局部变量，页3 卡同款坑）
    $b = [System.Windows.Markup.XamlReader]::Parse($ChainRowXaml)
    $c = @{ role = $role; nm = $nm; border = $b
            ttl = $b.FindName("ttl"); sub = $b.FindName("sub") }
    foreach ($pair in @(@("bDel", "Remove"), @("bDown", "Down"), @("bUp", "Up"))) {
        $btn = $b.FindName($pair[0])
        $btn.Tag = @{ role = $role; nm = $nm; act = $pair[1] }
        $btn.Add_Click({
            $t = $args[0].Tag
            switch ([string]$t.act) {
                "Remove" { Remove-ChainRow ([string]$t.role) ([string]$t.nm) }
                "Down"   { Move-ChainRow ([string]$t.role) ([string]$t.nm) 1 }
                "Up"     { Move-ChainRow ([string]$t.role) ([string]$t.nm) (-1) }
            }
        })
    }
    Update-ChainCardSubtitle $c
    return $c
}

function Rebuild-ChainCards([string]$role) {
    # 清容器 → 按链序建卡（Save-All→Sync-CloudUi 与初次加载共用；直枚举
    # $Script: 变量=只读，引用取用口径见 ChainRoles 段注）
    $list = $win.FindName($(if ($role -eq "asr") { "asrCloudList" } else { "llmCloudList" }))
    $list.Children.Clear()
    $Script:ChainCards[$role] = @()
    if ($role -eq "asr") {
        foreach ($nm in $Script:SelAsr) {
            $c = New-ChainCard $role ([string]$nm)
            $Script:ChainCards[$role] += ,$c
            [void]$list.Children.Add($c.border)
        }
    } else {
        foreach ($nm in $Script:SelLlm) {
            $c = New-ChainCard $role ([string]$nm)
            $Script:ChainCards[$role] += ,$c
            [void]$list.Children.Add($c.border)
        }
    }
}

function Move-ChainRow([string]$role, [string]$nm, [int]$delta) {
    # 卡上 ▲▼：改勾选序 → Save-All（越界=不动不存，同页3 Swap-Rows 口径；
    # 直写 $Script: 变量=引用取用口径见 ChainRoles 段注）
    if ($role -eq "asr") {
        $i = $Script:SelAsr.IndexOf($nm)
        if ($i -lt 0) { return }
        $j = $i + $delta
        if ($j -lt 0 -or $j -ge $Script:SelAsr.Count) { return }
        Move-Sel $Script:SelAsr $i $j
    } else {
        $i = $Script:SelLlm.IndexOf($nm)
        if ($i -lt 0) { return }
        $j = $i + $delta
        if ($j -lt 0 -or $j -ge $Script:SelLlm.Count) { return }
        Move-Sel $Script:SelLlm $i $j
    }
    $why = if ($role -eq "asr") { "云端识别链顺序已调整" } else { "云端整理链顺序已调整" }
    $null = Save-All $why
}

function Remove-ChainRow([string]$role, [string]$nm) {
    # 卡上 ✕：移出勾选（清单保留）→ Save-All
    if ($role -eq "asr") {
        if (-not $Script:SelAsr.Contains($nm)) { return }
        $Script:SelAsr.Remove($nm)
    } else {
        if (-not $Script:SelLlm.Contains($nm)) { return }
        $Script:SelLlm.Remove($nm)
    }
    $null = Save-All "「$nm」已移出云端$($Script:ChainRoles[$role].label)链（清单保留）"
}

function Join-ChainPlatform([string]$role, [string]$nm) {
    # 「云端模型」标题行「＋ 增加模型」弹菜单点选 → 勾入链尾（原「＋勾入」
    # 同款逻辑换容器；SelAsr/SelLlm 存纯平台名不变）
    if ($nm -eq "") { return }
    if ($role -eq "asr") {
        if ($Script:SelAsr.Contains($nm)) { return }
        [void]$Script:SelAsr.Add($nm)
    } else {
        if ($Script:SelLlm.Contains($nm)) { return }
        [void]$Script:SelLlm.Add($nm)
    }
    $null = Save-All "「$nm」已勾入云端$($Script:ChainRoles[$role].label)链"
}

function New-ChainCandidateMenu([string]$role) {
    # 候选菜单（只建不开，AutoSaveTest/ProbeDlg 直测项数）：候选=清单中带对应
    # 角色模型、未勾入（Get-ChainCandidates 现取）；空候选=禁用项提示
    $menu = New-Object System.Windows.Controls.ContextMenu
    $cands = Get-ChainCandidates $role
    $zh = $Script:ChainRoles[$role].label
    if ($cands.Count -eq 0) {
        $mi = New-Object System.Windows.Controls.MenuItem
        $mi.Header = "无可增加——先在「模型配置」页为平台填「$zh模型」"
        $mi.IsEnabled = $false
        [void]$menu.Items.Add($mi)
    } else {
        foreach ($cn in $cands) {
            $p = Find-Platform $cn
            $m = if ($p) { ([string]$p.($Script:ChainRoles[$role].model)).Trim() } else { "" }
            $mi = New-Object System.Windows.Controls.MenuItem
            $mi.Header = if ($m -ne "") { "$cn · $m" } else { $cn }
            $mi.Tag = @{ role = $role; nm = $cn }
            $mi.Add_Click({
                $t = $args[0].Tag
                Join-ChainPlatform ([string]$t.role) ([string]$t.nm)
            })
            [void]$menu.Items.Add($mi)
        }
    }
    return $menu
}

function Show-ChainCandidateMenu([string]$role, $btn) {
    $menu = New-ChainCandidateMenu $role
    $menu.PlacementTarget = $btn
    $menu.Placement = [System.Windows.Controls.Primitives.PlacementMode]::Bottom
    $menu.IsOpen = $true
}

function Sync-CloudUi {
    # 「语音」页 识别/整理 两卡卡片行重建（2026-12-24 晚令卡化轮：链行=页3
    # 平台卡同款单行卡，Rebuild-ChainCards 双角色共用；数据层零变化——
    # SelLlm/SelAsr 仍存纯平台名；旧列表重建+KeepSel 按名回选随撤）
    Rebuild-ChainCards "llm"
    Rebuild-ChainCards "asr"
    Update-CleanupStatus
    Update-AsrCloudStatus
}

function Update-CleanupStatus {
    $cleanupStatus = $win.FindName("cleanupStatus")
    if ($Script:SelLlm.Count -eq 0) {
        $cleanupStatus.Text = "⚠ 未勾选任何整理平台——整理无云端可用（建议至少勾入一个）"
        return
    }
    $fallback = if ($Script:SelLlm.Count -gt 1) { "；兜底 = " + (($Script:SelLlm[1..($Script:SelLlm.Count-1)]) -join " → ") } else { "（无兜底）" }
    $cleanupStatus.Text = "首选 = $($Script:SelLlm[0])$fallback（超时各按清单「整理超时ms」列）"
}

function Update-AsrCloudStatus {
    $asrCloudStatus = $win.FindName("asrCloudStatus")
    if ($Script:SelAsr.Count -eq 0) {
        $asrCloudStatus.Text = "云端识别链为空——转写只靠本地识别（未开启或 whisper 失败时该段转写失败；可勾入带识别模型的平台兜底）"
        return
    }
    $asrCloudStatus.Text = "云端识别链 = " + (($Script:SelAsr) -join " → ") + "（识别默认走云端；本地开启且失败或录音>60s 时按序兜底）"
}

function Populate-Grid {
    $Script:Rows.Clear()
    foreach ($r in $Script:Registry) {
        [void]$Script:Rows.Add([PSCustomObject]@{
            name = [string]$r.name; llm_model = [string]$r.llm_model; llm_timeout = [string]$r.llm_timeout
            asr_model = [string]$r.asr_model; asr_timeout = [string]$r.asr_timeout
            url = [string]$r.url; key = [string]$r.key; extra = [string]$r.extra })
    }
}

function Update-LocalStatus {
    # 页1 本地进程状态（5s 定时+Loaded 跑）。口径=Linux A31 + 主人 12-24 两令：
    # 状态行只报「端口是否在运行」单行；模型/PID 自动识别进端点卡只读框
    # （Set-RerankAutoRows）。页3 本地组已随 2026-12-24 主人令撤除；whisper 状态
    # 行在语音页「语音识别」卡（Update-AsrLocalStatus，同定时旁挂）。
    $rerankTitle = $win.FindName("rerankTitle")
    $rerankDetail = $win.FindName("rerankDetail")

    $st = Get-LlamaStatus
    $rerankTitle.Foreground = $(if ($st.running) { $Script:BrOk } else { $Script:BrErr })
    if ($st.running) {
        $rerankTitle.Text = "本地模型 :8080 · 运行中"
        $rerankDetail.Text = ""
    } else {
        $rerankTitle.Text = "本地模型 :8080 · 未运行"
        $rerankDetail.Text = "逐键重排暂不可用（重排静默跳过），云端链不受影响"
    }
    Set-RerankAutoRows ([string](Read-LocalLlmConf).model) $st
}

$Script:AsrLocalOpen = $true      # 本地模型组当前展开视觉（Set-AsrLocalRows 维护）
$Script:AsrLocalStateKey = ""     # 上次自动折叠规则应用的运行态（run/stop/bad）

function Set-AsrLocalRows([bool]$open) {
    # 本地模型组开合（标题行点击或自动规则；只动 asrLocalRows 容器可见性）
    $Script:AsrLocalOpen = $open
    $win.FindName("asrLocalRows").Visibility = if ($open) { "Visible" } else { "Collapsed" }
}

function Update-AsrLocalStatus {
    # 语音识别卡 本地模型组（页1 Update-LocalStatus 同一 5s 定时+Loaded 旁挂跑；
    # Linux 语音页 _status_apply 同口径）。标题行=组折叠头（▾/▸ 前缀+点击开合）：
    # 未运行/地址无效缺省折叠、运行中展开；运行态翻转时重置手动开合并应用缺省，
    # 同一运行态内 5s 定时不覆盖手动选择。地址无效=红字报错不探测。本地模型只读
    # 框=按端口对号进程命令行 -m/--model 自检（PID 同款机制；无本机进程=隧道/
    # 远端「无法自检（非本机进程）」；本机进程但无 -m=「无法自检」；未运行显
    # voice.json 现值=下次拉起生效）。PID 四态=本机 whisper-server（按 --port
    # 对号）/ 无本机进程而端口在听=监听者名·疑似隧道远端 / 监听进程未知 /
    # 未运行（Linux pid_status_text 同款文案）。
    $title = $win.FindName("asrLocalTitle")
    $mBox = $win.FindName("asrLocalModel")
    $pBox = $win.FindName("asrLocalPid")
    $base = Get-AsrEndpointBase
    $port = 9081
    $valid = $true
    try {
        $u = [uri]$base
        if ($u.Port -gt 0) { $port = $u.Port }
        if (-not (($u.Scheme -eq "http") -or ($u.Scheme -eq "https")) -or ("$($u.Host)" -eq "")) { $valid = $false }
    } catch { $valid = $false }
    $st = $null
    $stateKey = "run"
    if (-not $valid) {
        $stateKey = "bad"
    } else {
        $st = Get-WhisperStatus $base $port
        if (-not $st.running) { $stateKey = "stop" }
    }
    if ($stateKey -ne $Script:AsrLocalStateKey) {
        $Script:AsrLocalStateKey = $stateKey
        Set-AsrLocalRows ($stateKey -eq "run")
    }
    $arrow = if ($Script:AsrLocalOpen) { "▾" } else { "▸" }
    $mTxt = "—"
    if ($stateKey -eq "run") {
        $title.Foreground = $Script:BrOk
        $title.Text = "$arrow 本地模型 :$port · 运行中"
        $dm = ([string]$st.model).Trim()
        if ($dm -ne "") { $mTxt = [IO.Path]::GetFileName($dm) }
        elseif (([string]$st.pid).Trim() -ne "") { $mTxt = "无法自检" }
        else { $mTxt = "无法自检（非本机进程）" }
    } elseif ($stateKey -eq "stop") {
        $title.Foreground = $Script:BrErr
        $title.Text = "$arrow 本地模型 :$port · 未运行"
        $cfg = Resolve-WhisperModel
        if ($cfg -ne "") { $mTxt = [IO.Path]::GetFileName($cfg) }
    } else {
        $title.Foreground = $Script:BrErr
        $title.Text = "$arrow 本地模型 · 地址无效"
    }
    if ($mBox.Text -ne $mTxt) { $mBox.Text = $mTxt }
    $pTxt = "未运行"; $pFg = $Script:BrSub
    if ($stateKey -eq "run") {
        $pp = ([string]$st.pid).Trim()
        $ll = ([string]$st.listener).Trim()
        if ($pp -ne "") { $pTxt = "$pp（本机 whisper-server）" }
        elseif ($ll -ne "") { $pTxt = "无本机进程 · $ll · 疑似隧道/远端" }
        else { $pTxt = "监听进程未知" }
    }
    if ($pBox.Text -ne $pTxt) { $pBox.Text = $pTxt }
    $pBox.Foreground = $pFg
}

$win.FindName("asrLocalTitle").Add_MouseLeftButtonUp({
    # 折叠头点击开合；重刷只为箭头（运行态未变不会动开合=手动选择保持）
    Set-AsrLocalRows (-not $Script:AsrLocalOpen)
    Update-AsrLocalStatus
})

# ---- 「语音」页「上屏方式」卡开关（点选即写 input.conf「语音编辑窗」；win
#      前端每语音会话现读、server 热重载——保存即生效无需重启输入法）----
function Sync-VoiceEditorUi {
    $on = Read-VoiceEditorConf
    $Script:VoiceEditorSyncing = $true
    try {
        $win.FindName("rbDirect").IsChecked = (-not $on)
        $win.FindName("rbEditor").IsChecked = $on
    } finally {
        $Script:VoiceEditorSyncing = $false
    }
}

$win.FindName("rbDirect").Add_Checked({
    if ($Script:VoiceEditorSyncing) { return }
    try {
        Write-VoiceEditorConf $false
        Set-Status "上屏方式已改为「直接上屏」（语音编辑窗=0 已写入；下次语音起生效，无需重启输入法）" $false
    } catch { Set-Status "写入 input.conf 失败: $($_.Exception.Message)" $true }
})
$win.FindName("rbEditor").Add_Checked({
    if ($Script:VoiceEditorSyncing) { return }
    try {
        Write-VoiceEditorConf $true
        Set-Status "上屏方式已改为「弹出编辑窗」（语音编辑窗=1 已写入；下次语音起生效，无需重启输入法）" $false
    } catch { Set-Status "写入 input.conf 失败: $($_.Exception.Message)" $true }
})

# ---- 页1「本地端点」（local-llm.conf 首节 地址/模型/超时；600ms 去抖落盘，
#      server 每次调用现读=保存即生效——Linux 逐键重排页 _on_local_llm 同口径；
#      超时无效输入回弹上一有效值=SpinRow 语义）----
$Script:RerankSyncing = $false
$Script:RerankTimeoutLast = "0"
$Script:RerankTimer = New-Object System.Windows.Threading.DispatcherTimer
$Script:RerankTimer.Interval = [TimeSpan]::FromMilliseconds(600)
$Script:RerankTimer.Add_Tick({
    $Script:RerankTimer.Stop()
    Save-RerankEndpoint
})

function Sync-RerankEndpointUi {
    # 磁盘 → 字段（初载；RerankSyncing 挡 TextChanged 回环）。模型/PID 两框=
    # 只读展示位，由 Update-LocalStatus 定稿（conf 现值优先/自动识别），此处不碰
    $c = Read-LocalLlmConf
    $n = Normalize-RerankTimeout ([string]$c.timeout)
    if ($null -eq $n) { $n = @{ conf = ""; display = "0" } }
    $Script:RerankSyncing = $true
    try {
        $win.FindName("rerankUrl").Text = ([string]$c.url).Trim()
        $win.FindName("rerankTimeout").Text = $n.display
        $Script:RerankTimeoutLast = $n.display
    } finally {
        $Script:RerankSyncing = $false
    }
}

function Set-RerankAutoRows($confModel, $st) {
    # 页1「模型」「PID」两框=只读自动识别展示（主人 12-24 两令：模型按端口自动
    # 识别；PID 分辨 SSH 隧道/本地模型。不能手动修改）。模型 = conf 现值优先
    # （手填仍生效=请求会带它，正常前景），留空则灰字展示 /v1/models 现役名
    # （在线）或待识别（离线）。PID = 本机 llama-server PID；无本机进程而端口
    # 在听 = 监听者名+疑似隧道；未运行 = 未运行。
    $mBox = $win.FindName("rerankModel")
    $pBox = $win.FindName("rerankPid")
    $cm = ([string]$confModel).Trim()
    $mTxt = "未运行 · 待自动识别"; $mFg = $Script:BrSub
    if ($cm -ne "") { $mTxt = $cm; $mFg = $Script:BrFg }
    elseif ($st.running) {
        $pm = ([string]$st.model).Trim()
        $mTxt = if ($pm -ne "") { $pm } else { "模型名未知" }
    }
    $pTxt = "未运行"; $pFg = $Script:BrSub
    if ($st.running) {
        $pp = ([string]$st.pid).Trim()
        $ll = ([string]$st.listener).Trim()
        if ($pp -ne "") { $pTxt = "$pp（本机 llama-server）" }
        elseif ($ll -ne "") { $pTxt = "无本机进程 · $ll · 疑似隧道/远端" }
        else { $pTxt = "监听进程未知" }
    }
    if ($mBox.Text -ne $mTxt) { $mBox.Text = $mTxt }
    $mBox.Foreground = $mFg
    if ($pBox.Text -ne $pTxt) { $pBox.Text = $pTxt }
    $pBox.Foreground = $pFg
}

function Save-RerankEndpoint {
    # 字段 → local-llm.conf（超时 0/空=留空=服务端默认 250ms）
    if ($Script:RerankSyncing) { return }
    $tBox = $win.FindName("rerankTimeout")
    $n = Normalize-RerankTimeout $tBox.Text
    if ($null -eq $n) {
        $tBox.Text = $Script:RerankTimeoutLast
        Set-Status "超时须为 0-60000 的整数（0=留空，服务端默认 250ms）——已回弹上一值" $true
        return
    }
    $Script:RerankTimeoutLast = $n.display
    if ($tBox.Text -ne $n.display) {
        $Script:RerankSyncing = $true
        $tBox.Text = $n.display
        $Script:RerankSyncing = $false
    }
    try {
        # model 不取框（只读展示位）：传 conf 现值 = 编辑器永不覆盖该字段（手填文件仍生效）
        Write-LocalLlmConf $win.FindName("rerankUrl").Text ([string](Read-LocalLlmConf).model) $n.conf
        Set-Status "本地重排端点已保存（server 现读，保存即生效）" $false
    } catch {
        Set-Status "local-llm.conf 写入失败: $($_.Exception.Message)" $true
    }
}

function Kick-RerankTimer {
    if ($Script:RerankSyncing) { return }
    $Script:RerankTimer.Stop()
    $Script:RerankTimer.Start()
}
$win.FindName("rerankUrl").Add_TextChanged({ Kick-RerankTimer })
$win.FindName("rerankTimeout").Add_TextChanged({ Kick-RerankTimer })

# 状态/自动识别 5s 定时探测（Linux 同款节奏；127.0.0.1 形态 connection-refused
# 即时返回不卡 UI，远端地址才可能短暂等待）
$Script:LocalStatusTimer = New-Object System.Windows.Threading.DispatcherTimer
$Script:LocalStatusTimer.Interval = [TimeSpan]::FromSeconds(5)
$Script:LocalStatusTimer.Add_Tick({ Update-LocalStatus; Update-AsrLocalStatus })
$win.FindName("rerankTimeoutDec").Add_Click({
    $n = Normalize-RerankTimeout $win.FindName("rerankTimeout").Text
    $v = if ($null -ne $n) { ([long]$n.display) } else { 0L }
    $win.FindName("rerankTimeout").Text = "$([Math]::Max(0, $v - 100))"
})
$win.FindName("rerankTimeoutInc").Add_Click({
    $n = Normalize-RerankTimeout $win.FindName("rerankTimeout").Text
    $v = if ($null -ne $n) { ([long]$n.display) } else { 0L }
    $win.FindName("rerankTimeout").Text = "$([Math]::Min(60000, $v + 100))"
})

# ---- 页2「语音识别」卡 本地端点（input.conf「语音本地端点/超时」两键；600ms
#      去抖落盘，server 转写臂每轮现读=保存即生效**不须重启**——Linux 语音页
#      _on_local_asr 同口径；超时无效输入回弹上一有效值=SpinRow 语义）----
$Script:AsrSyncing = $false
$Script:AsrTimeoutLast = "0"
$Script:AsrEpTimer = New-Object System.Windows.Threading.DispatcherTimer
$Script:AsrEpTimer.Interval = [TimeSpan]::FromMilliseconds(600)
$Script:AsrEpTimer.Add_Tick({
    $Script:AsrEpTimer.Stop()
    Save-AsrEndpoint
})

function Sync-AsrEndpointUi {
    # 磁盘 → 字段（初载；AsrSyncing 挡 TextChanged 回环）。端点 conf 无值=框内
    # 显示缺省但不回写（Linux sync_all 同款）；PID 框=只读展示位由
    # Update-AsrLocalStatus 定稿，此处不碰。
    $ep = Read-InputKey -Keys @("语音本地端点", "voice_local_asr_url")
    if ($ep -eq "") { $ep = $Script:AsrDefaultUrl }
    $n = Normalize-AsrTimeout (Read-InputKey -Keys @("语音本地超时毫秒", "voice_local_asr_timeout_ms"))
    if ($null -eq $n) { $n = @{ conf = "0"; display = "0" } }
    $Script:AsrSyncing = $true
    try {
        $win.FindName("asrLocalUrl").Text = $ep
        $win.FindName("asrLocalTimeout").Text = $n.display
        $Script:AsrTimeoutLast = $n.display
    } finally {
        $Script:AsrSyncing = $false
    }
}

function Save-AsrEndpoint {
    # 字段 → input.conf 两键，各自与现值不同才落键（免得只改地址也冒超时键、
    # 反之亦然；Linux _write_local_asr 同纪律）；端点清空=写空值=回落缺省。
    if ($Script:AsrSyncing) { return }
    $tBox = $win.FindName("asrLocalTimeout")
    $n = Normalize-AsrTimeout $tBox.Text
    if ($null -eq $n) {
        $tBox.Text = $Script:AsrTimeoutLast
        Set-Status "超时须为 0-120000 的整数（0=服务端默认 25000 毫秒）——已回弹上一值" $true
        return
    }
    $Script:AsrTimeoutLast = $n.display
    if ($tBox.Text -ne $n.display) {
        $Script:AsrSyncing = $true
        $tBox.Text = $n.display
        $Script:AsrSyncing = $false
    }
    try {
        $curEp = Read-InputKey -Keys @("语音本地端点", "voice_local_asr_url")
        $newEp = ([string]$win.FindName("asrLocalUrl").Text).Trim()
        $changed = $false
        if ($newEp -ne $curEp) {
            Write-InputKey -Key "语音本地端点" -Aliases @("voice_local_asr_url") `
                -Comment "本地识别 whisper-server 基址（缺省 http://127.0.0.1:9081；server 转写臂每轮现读=保存即生效；清空=回落缺省）" `
                -Value $newEp `
                -NewFileLines @("# 灵犀输入法配置（win 前端与 server 共读）")
            $changed = $true
        }
        $curT = Read-InputKey -Keys @("语音本地超时毫秒", "voice_local_asr_timeout_ms")
        $curTn = Normalize-AsrTimeout $curT
        $curDisp = if ($null -ne $curTn) { $curTn.display } else { [string]$curT }
        if ($n.display -ne $curDisp) {
            Write-InputKey -Key "语音本地超时毫秒" -Aliases @("voice_local_asr_timeout_ms") `
                -Comment "本地转写单次超时档位（毫秒）；0=服务端默认 25000" `
                -Value $n.display `
                -NewFileLines @("# 灵犀输入法配置（win 前端与 server 共读）")
            $changed = $true
        }
        if ($changed) { Set-Status "本地识别端点已保存（server 转写臂每轮现读，保存即生效）" $false }
        Update-AsrLocalStatus
    } catch {
        Set-Status "input.conf 写入失败: $($_.Exception.Message)" $true
    }
}

function Kick-AsrTimer {
    if ($Script:AsrSyncing) { return }
    $Script:AsrEpTimer.Stop()
    $Script:AsrEpTimer.Start()
}
$win.FindName("asrLocalUrl").Add_TextChanged({ Kick-AsrTimer })
$win.FindName("asrLocalTimeout").Add_TextChanged({ Kick-AsrTimer })
$win.FindName("asrTimeoutDec").Add_Click({
    $n = Normalize-AsrTimeout $win.FindName("asrLocalTimeout").Text
    $v = if ($null -ne $n) { ([long]$n.display) } else { 0L }
    $win.FindName("asrLocalTimeout").Text = "$([Math]::Max(0, $v - 500))"
})
$win.FindName("asrTimeoutInc").Add_Click({
    $n = Normalize-AsrTimeout $win.FindName("asrLocalTimeout").Text
    $v = if ($null -ne $n) { ([long]$n.display) } else { 0L }
    $win.FindName("asrLocalTimeout").Text = "$([Math]::Min(120000, $v + 500))"
})

# ---- 语音页 识别/整理 两卡「云端模型」标题行「＋ 增加模型」（2026-12-24 晚令
#      卡化轮：点弹候选菜单勾入链；行内 ✕▲▼ 由 New-ChainCard 挂线=Remove/
#      Move-ChainRow，链行操作全部经 Save-All 改动即存。旧九钮处理器与
#      Join-AsrPlatform 随卡化撤除）----
$win.FindName("btnAsrAddModel").Add_Click({
    Show-ChainCandidateMenu "asr" $args[0]
})
$win.FindName("btnLlmAddModel").Add_Click({
    Show-ChainCandidateMenu "llm" $args[0]
})

# ---- 页3 云端平台卡（2026-12-24 主人令「取消本地模型，仅保留云端模型；界面按
#      Linux」：DataGrid 撤除，改 Linux settings/lingxi-settings.py PlatformRow
#      同款卡片列表。数据层零变化=仍是 $Script:Rows 行对象 + Save-All 全套语义，
#      卡编辑框 TextChanged/PasswordChanged 即回写行对象，500ms 去抖落盘。
#      事件一律经 $args[0].Tag 携带本卡引用——处理器脚本块不捕获函数局部变量
#      （PS 脚本块作用域坑，同模板对话框 2110 段教训），只有 $Script: 可靠）----
$Script:Cards = @()           # 每卡 @{ row; border; ttl; sub; flds; chev; keyPw; keyTx }
$Script:CardSyncing = $false  # 重建/回填期间挡 TextChanged→保存回环

$Script:CardSaveTimer = New-Object System.Windows.Threading.DispatcherTimer
$Script:CardSaveTimer.Interval = [TimeSpan]::FromMilliseconds(500)
$Script:CardSaveTimer.Add_Tick({
    $Script:CardSaveTimer.Stop()
    Save-All "清单已更新" | Out-Null
})
function Kick-CardSave {
    if ($Script:CardSyncing) { return }
    $Script:CardSaveTimer.Stop()
    $Script:CardSaveTimer.Start()
}

# 单卡 XAML（每卡独立 Parse=独立 NameTree，控件名可跨卡重名；显式色值不走
# StaticResource——挂进主窗树后隐式 Button/TextBox 深色样式生效，字段框再以
# 本地属性覆盖成 GTK EntryRow 同款透明底+底线）。
$PlatformCardXaml = @'
<Border xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Background="#262626" BorderBrush="#3a3a3a" BorderThickness="1"
        CornerRadius="6" Padding="14,10,12,12" Margin="0,0,0,10">
  <StackPanel>
    <Grid x:Name="hdr" Background="Transparent" Cursor="Hand">
      <Grid.ColumnDefinitions>
        <ColumnDefinition Width="*"/>
        <ColumnDefinition Width="Auto"/>
      </Grid.ColumnDefinitions>
      <StackPanel Grid.Column="0" VerticalAlignment="Center">
        <TextBlock x:Name="ttl" FontSize="14.5" FontWeight="SemiBold" Foreground="#f2f2f2"
                   TextTrimming="CharacterEllipsis"/>
        <TextBlock x:Name="sub" FontSize="12.5" Foreground="#9d9d9d" Margin="0,3,0,0"
                   TextTrimming="CharacterEllipsis"/>
      </StackPanel>
      <StackPanel Grid.Column="1" Orientation="Horizontal" VerticalAlignment="Center">
        <Button x:Name="bDel" Content="&#xE74D;" FontFamily="Segoe MDL2 Assets" FontSize="12"
                Width="32" Height="26" Padding="0" Margin="0,0,6,0" ToolTip="删除平台（.bak 保留上一版）"/>
        <Button x:Name="bTest" Content="连接检测" FontSize="12"
                Height="26" Padding="8,0" Margin="0,0,6,0" ToolTip="连接检测"/>
        <Button x:Name="bDown" Content="&#xE70D;" FontFamily="Segoe MDL2 Assets" FontSize="11"
                Width="32" Height="26" Padding="0" Margin="0,0,6,0" ToolTip="下移"/>
        <Button x:Name="bUp" Content="&#xE70E;" FontFamily="Segoe MDL2 Assets" FontSize="11"
                Width="32" Height="26" Padding="0" Margin="0,0,6,0" ToolTip="上移（清单序）"/>
        <Button x:Name="bChev" Content="&#xE70D;" FontFamily="Segoe MDL2 Assets" FontSize="11"
                Width="32" Height="26" Padding="0" ToolTip="展开 / 收起"/>
      </StackPanel>
    </Grid>
    <StackPanel x:Name="flds" Visibility="Collapsed" Margin="0,4,0,0">
      <Grid Margin="0,8,0,0">
        <Grid.RowDefinitions>
          <RowDefinition Height="Auto"/>
          <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>
        <TextBlock Grid.Row="0" Text="名称" FontSize="12.5" Foreground="#9d9d9d"/>
        <TextBox x:Name="f_name" Grid.Row="1" Background="Transparent" BorderThickness="0,0,0,1"
                 BorderBrush="#3a3a3a" Padding="0,3" FontSize="14" VerticalContentAlignment="Center"/>
      </Grid>
      <Grid Margin="0,8,0,0">
        <Grid.RowDefinitions>
          <RowDefinition Height="Auto"/>
          <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>
        <TextBlock Grid.Row="0" Text="地址（完整请求路径，server 不自动拼 /v1/chat/completions）"
                   FontSize="12.5" Foreground="#9d9d9d"/>
        <TextBox x:Name="f_url" Grid.Row="1" Background="Transparent" BorderThickness="0,0,0,1"
                 BorderBrush="#3a3a3a" Padding="0,3" FontSize="14" VerticalContentAlignment="Center"/>
      </Grid>
      <Grid Margin="0,8,0,0">
        <Grid.RowDefinitions>
          <RowDefinition Height="Auto"/>
          <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>
        <TextBlock Grid.Row="0" Text="API KEY" FontSize="12.5" Foreground="#9d9d9d"/>
        <Grid Grid.Row="1">
          <Grid.ColumnDefinitions>
            <ColumnDefinition Width="*"/>
            <ColumnDefinition Width="Auto"/>
          </Grid.ColumnDefinitions>
          <PasswordBox x:Name="f_key" Grid.Column="0" Background="Transparent" Foreground="#f2f2f2"
                       CaretBrush="#f2f2f2" BorderThickness="0,0,0,1" BorderBrush="#3a3a3a"
                       Padding="0,3" FontSize="14" VerticalContentAlignment="Center"/>
          <TextBox x:Name="f_keyT" Grid.Column="0" Background="Transparent" BorderThickness="0,0,0,1"
                   BorderBrush="#3a3a3a" Padding="0,3" FontSize="14" VerticalContentAlignment="Center"
                   Visibility="Collapsed"/>
          <Button x:Name="f_eye" Grid.Column="1" Content="&#xE7B3;" FontFamily="Segoe MDL2 Assets"
                  FontSize="12" Width="32" Height="26" Padding="0" Margin="10,2,0,0"
                  VerticalAlignment="Bottom" ToolTip="显示 / 隐藏明文"/>
        </Grid>
      </Grid>
      <Grid Margin="0,8,0,0">
        <Grid.RowDefinitions>
          <RowDefinition Height="Auto"/>
          <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>
        <TextBlock Grid.Row="0" Text="整理模型（留空=不参与整理）" FontSize="12.5" Foreground="#9d9d9d"/>
        <TextBox x:Name="f_llm" Grid.Row="1" Background="Transparent" BorderThickness="0,0,0,1"
                 BorderBrush="#3a3a3a" Padding="0,3" FontSize="14" VerticalContentAlignment="Center"/>
      </Grid>
      <Grid Margin="0,8,0,0">
        <Grid.RowDefinitions>
          <RowDefinition Height="Auto"/>
          <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>
        <TextBlock Grid.Row="0" Text="整理超时（毫秒，空白=服务端默认）" FontSize="12.5" Foreground="#9d9d9d"/>
        <TextBox x:Name="f_llmt" Grid.Row="1" Background="Transparent" BorderThickness="0,0,0,1"
                 BorderBrush="#3a3a3a" Padding="0,3" FontSize="14" VerticalContentAlignment="Center"/>
      </Grid>
      <Grid Margin="0,8,0,0">
        <Grid.RowDefinitions>
          <RowDefinition Height="Auto"/>
          <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>
        <TextBlock Grid.Row="0" Text="识别模型（留空=不参与识别）" FontSize="12.5" Foreground="#9d9d9d"/>
        <TextBox x:Name="f_asr" Grid.Row="1" Background="Transparent" BorderThickness="0,0,0,1"
                 BorderBrush="#3a3a3a" Padding="0,3" FontSize="14" VerticalContentAlignment="Center"/>
      </Grid>
      <Grid Margin="0,8,0,0">
        <Grid.RowDefinitions>
          <RowDefinition Height="Auto"/>
          <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>
        <TextBlock Grid.Row="0" Text="识别超时（毫秒）" FontSize="12.5" Foreground="#9d9d9d"/>
        <TextBox x:Name="f_asrt" Grid.Row="1" Background="Transparent" BorderThickness="0,0,0,1"
                 BorderBrush="#3a3a3a" Padding="0,3" FontSize="14" VerticalContentAlignment="Center"/>
      </Grid>
      <Grid Margin="0,8,0,0">
        <Grid.RowDefinitions>
          <RowDefinition Height="Auto"/>
          <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>
        <TextBlock Grid.Row="0" Text="扩展参数 JSON（单行对象，仅整理请求体）" FontSize="12.5" Foreground="#9d9d9d"/>
        <TextBox x:Name="f_extra" Grid.Row="1" Background="Transparent" BorderThickness="0,0,0,1"
                 BorderBrush="#3a3a3a" Padding="0,3" FontSize="14" VerticalContentAlignment="Center"/>
      </Grid>
    </StackPanel>
  </StackPanel>
</Border>
'@

# 字段名 → 卡内控件名（顺序=Linux PlatformRow.FIELDS 同款）
$Script:CardFields = @(
    @("name", "f_name"), @("url", "f_url"), @("key", "f_key"), @("llm_model", "f_llm"),
    @("llm_timeout", "f_llmt"), @("asr_model", "f_asr"), @("asr_timeout", "f_asrt"),
    @("extra", "f_extra")
)

function Update-CardSubtitle($c) {
    # 折叠头两行 = Linux ExpanderRow 同款：题=名称（空=「(未命名)」），副题=
    # 「整理 X · 识别 Y」/「未配置任何角色模型」
    $r = $c.row
    $nm = ([string]$r.name).Trim()
    $c.ttl.Text = $(if ($nm -ne "") { $nm } else { "(未命名)" })
    $parts = @()
    if (([string]$r.llm_model).Trim() -ne "") { $parts += "整理 " + ([string]$r.llm_model).Trim() }
    if (([string]$r.asr_model).Trim() -ne "") { $parts += "识别 " + ([string]$r.asr_model).Trim() }
    $c.sub.Text = $(if ($parts.Count -gt 0) { $parts -join " · " } else { "未配置任何角色模型" })
}

function New-PlatformCard([int]$idx) {
    # 构建第 idx 张卡：Parse→回填→挂事件（回填期间 $Script:CardSyncing 挡回环）
    $row = $Script:Rows[$idx]
    $b = [System.Windows.Markup.XamlReader]::Parse($PlatformCardXaml)
    $c = @{ row = $row; border = $b
            ttl = $b.FindName("ttl"); sub = $b.FindName("sub"); flds = $b.FindName("flds")
            chev = $b.FindName("bChev"); keyPw = $b.FindName("f_key"); keyTx = $b.FindName("f_keyT") }
    foreach ($f in $Script:CardFields) {
        if ($f[0] -eq "key") { $c.keyPw.Password = [string]$row.key; continue }
        $box = $b.FindName($f[1])
        $box.Tag = @{ ref = $c; f = $f[0] }
        $box.Text = [string]$row.($f[0])
        $box.Add_TextChanged({
            $t = $args[0].Tag
            if ($Script:CardSyncing) { return }
            $t.ref.row.($t.f) = $args[0].Text
            Update-CardSubtitle $t.ref
            Kick-CardSave
        })
    }
    # KEY：PasswordChanged 回写行对象；明文框（眼睛切换后才可见）同 key 列回写；
    # 眼睛=两框互切同步值
    $c.keyPw.Tag = @{ ref = $c }
    $c.keyPw.Add_PasswordChanged({
        $t = $args[0].Tag
        if ($Script:CardSyncing) { return }
        $t.ref.row.key = $args[0].Password
        Kick-CardSave
    })
    $c.keyTx.Tag = @{ ref = $c; f = "key" }
    $c.keyTx.Add_TextChanged({
        $t = $args[0].Tag
        if ($Script:CardSyncing) { return }
        $t.ref.row.($t.f) = $args[0].Text
        Kick-CardSave
    })
    $eye = $b.FindName("f_eye")
    $eye.Tag = $c
    $eye.Add_Click({
        $c = $args[0].Tag
        if ($c.keyTx.Visibility -eq "Visible") {
            $c.keyPw.Password = $c.keyTx.Text
            $c.keyTx.Visibility = "Collapsed"; $c.keyPw.Visibility = "Visible"
        } else {
            $c.keyTx.Text = $c.keyPw.Password
            $c.keyPw.Visibility = "Collapsed"; $c.keyTx.Visibility = "Visible"
        }
    })
    # 卡头五钮（Tag=本卡引用；顺序同 Linux 截图：删除/连接检测/下移/上移/展开）
    foreach ($pair in @(@("bDel", "Del"), @("bTest", "Test"), @("bDown", "Down"),
                        @("bUp", "Up"), @("bChev", "Chev"))) {
        $btn = $b.FindName($pair[0])
        $btn.Tag = $c
    }
    $b.FindName("bDel").Add_Click({
        $c = $args[0].Tag
        Remove-PlatformRow $c
    })
    $b.FindName("bTest").Add_Click({
        $c = $args[0].Tag
        Test-PlatformRow $c
    })
    $b.FindName("bDown").Add_Click({
        $c = $args[0].Tag
        Move-PlatformRow $c 1
    })
    $b.FindName("bUp").Add_Click({
        $c = $args[0].Tag
        Move-PlatformRow $c -1
    })
    $b.FindName("bChev").Add_Click({
        $c = $args[0].Tag
        $open = $c.flds.Visibility -ne "Visible"
        $c.flds.Visibility = $(if ($open) { "Visible" } else { "Collapsed" })
        # 运行时设 Content：MDL2 字符用 [char]，XML 实体只在 Parse 时解析
        $c.chev.Content = $(if ($open) { "" + [char]0xE70E } else { "" + [char]0xE70D })
    })
    $hdr = $b.FindName("hdr")
    $hdr.Tag = $c
    $hdr.Add_MouseLeftButtonUp({
        # 点卡头空白=同展开钮（按钮自身吞 MouseLeftButtonUp，不串）
        $c = $args[0].Tag
        $open = $c.flds.Visibility -ne "Visible"
        $c.flds.Visibility = $(if ($open) { "Visible" } else { "Collapsed" })
        $c.chev.Content = $(if ($open) { "" + [char]0xE70E } else { "" + [char]0xE70D })
    })
    Update-CardSubtitle $c
    return $c
}

function Rebuild-PlatformCards {
    $list = $win.FindName("platformList")
    $Script:CardSyncing = $true
    try {
        $list.Children.Clear()
        $Script:Cards = @()
        for ($i = 0; $i -lt $Script:Rows.Count; $i++) {
            $c = New-PlatformCard $i
            $Script:Cards += ,$c
            [void]$list.Children.Add($c.border)
        }
    } finally { $Script:CardSyncing = $false }
}

function Swap-Rows([int]$a, [int]$b) {
    if ($a -lt 0 -or $b -lt 0 -or $a -ge $Script:Rows.Count -or $b -ge $Script:Rows.Count -or $a -eq $b) { return }
    $tmp = $Script:Rows[$a]
    $Script:Rows[$a] = $Script:Rows[$b]
    $Script:Rows[$b] = $tmp
    Rebuild-PlatformCards
    Save-All "清单顺序已调整" | Out-Null
}

function Move-PlatformRow($c, [int]$delta) {
    $i = $Script:Rows.IndexOf([object]$c.row)
    if ($i -lt 0) { return }
    Swap-Rows $i ($i + $delta)
}

function Remove-PlatformRow($c) {
    $i = $Script:Rows.IndexOf([object]$c.row)
    if ($i -lt 0) { return }
    $nm = ([string]$c.row.name).Trim()
    $Script:Rows.RemoveAt($i)
    Rebuild-PlatformCards
    Save-All "已删除平台「$nm」（清单与服务链同步更新；.bak 里还有上一版）" | Out-Null
}

function Test-PlatformRow($c) {
    $r = $c.row
    if (([string]$r.llm_model).Trim() -eq "") {
        [void][System.Windows.MessageBox]::Show($win, "该平台未填「整理模型」，连接检测不可用", "连接检测")
        return
    }
    $p = @{ url = [string]$r.url; model = [string]$r.llm_model; key = [string]$r.key; extra = [string]$r.extra }
    $res = Test-Endpoint $p
    $tag = if ($res.ok) { "✅ 通过" } else { "❌ 失败" }
    $icon = if ($res.ok) { [System.Windows.MessageBoxImage]::Information } else { [System.Windows.MessageBoxImage]::Error }
    [void][System.Windows.MessageBox]::Show($win, "$tag`n$($res.msg)", ("连接检测 · " + [string]$r.name), 'OK', $icon)
}
# ---- 平台模板对话框（2026-12-24 主人拍板「三平台固定参数，贴 key 即用」；与 Linux
#      settings/lingxi-settings.py PresetAddDialog 同语义）。深色控件=合并主窗
#      $win.Resources（隐式 Button/TextBox/ComboBox 样式随字典生效，模板零复制）；
#      对话框私有控件（标签/CheckBox/AccentBtn）在本 XAML 自带深色样式。事件处理
#      器一律经 $Script:PresetDlg.FindName 取控件——处理器脚本块不捕获函数局部
#      变量（PS 脚本块作用域坑），只有 $Script: 可靠。----
$PresetDlgXaml = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="新增平台" Width="560" SizeToContent="Height"
        WindowStartupLocation="CenterOwner" ResizeMode="NoResize"
        Background="#202020"
        FontFamily="Segoe UI Variable Text, Microsoft YaHei UI" FontSize="14">
  <Window.Resources>
    <SolidColorBrush x:Key="FgD" Color="#f2f2f2"/>
    <SolidColorBrush x:Key="SubD" Color="#9d9d9d"/>
    <Style x:Key="DlgLbl" TargetType="TextBlock">
      <Setter Property="Foreground" Value="{StaticResource FgD}"/>
      <Setter Property="Margin" Value="0,14,0,6"/>
    </Style>
    <Style x:Key="DlgSub" TargetType="TextBlock">
      <Setter Property="Foreground" Value="{StaticResource SubD}"/>
      <Setter Property="FontSize" Value="12.5"/>
      <Setter Property="TextWrapping" Value="Wrap"/>
    </Style>
    <!-- 深色复选框（主窗无 CheckBox 用例；模板照 RadioButton 深色修法） -->
    <Style TargetType="CheckBox">
      <Setter Property="Foreground" Value="{StaticResource FgD}"/>
      <Setter Property="FontSize" Value="13"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="Template">
        <Setter.Value>
          <ControlTemplate TargetType="CheckBox">
            <StackPanel Orientation="Horizontal" Background="Transparent">
              <Border x:Name="box" Width="16" Height="16" CornerRadius="3" VerticalAlignment="Center"
                      Background="#2d2d2d" BorderBrush="#4a4a4a" BorderThickness="1" Margin="0,0,8,0">
                <Path x:Name="tick" Data="M3,8 L6.5,11.5 13,4" Stroke="#4cc2ff" StrokeThickness="2"
                      Visibility="Hidden" StrokeStartLineCap="Round" StrokeEndLineCap="Round"/>
              </Border>
              <ContentPresenter VerticalAlignment="Center"/>
            </StackPanel>
            <ControlTemplate.Triggers>
              <Trigger Property="IsChecked" Value="True">
                <Setter TargetName="tick" Property="Visibility" Value="Visible"/>
              </Trigger>
              <Trigger Property="IsMouseOver" Value="True">
                <Setter TargetName="box" Property="BorderBrush" Value="#9d9d9d"/>
              </Trigger>
              <Trigger Property="IsEnabled" Value="False">
                <Setter Property="Opacity" Value="0.4"/>
              </Trigger>
            </ControlTemplate.Triggers>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
    </Style>
    <Style x:Key="AccentBtn" TargetType="Button">
      <Setter Property="Background" Value="#4cc2ff"/>
      <Setter Property="Foreground" Value="#111111"/>
      <Setter Property="FontSize" Value="13"/>
      <Setter Property="Padding" Value="18,6"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="Template">
        <Setter.Value>
          <ControlTemplate TargetType="Button">
            <Border x:Name="bd" Background="{TemplateBinding Background}"
                    BorderBrush="{TemplateBinding Background}" BorderThickness="1" CornerRadius="4">
              <ContentPresenter Margin="{TemplateBinding Padding}"
                                HorizontalAlignment="Center" VerticalAlignment="Center"/>
            </Border>
            <ControlTemplate.Triggers>
              <Trigger Property="IsMouseOver" Value="True">
                <Setter TargetName="bd" Property="Background" Value="#6bceff"/>
              </Trigger>
              <Trigger Property="IsPressed" Value="True">
                <Setter TargetName="bd" Property="Background" Value="#3aa8dd"/>
              </Trigger>
            </ControlTemplate.Triggers>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
    </Style>
  </Window.Resources>
  <StackPanel Margin="26,22,26,24">
    <TextBlock Style="{StaticResource DlgLbl}" Margin="0,0,0,6" Text="平台模板"/>
    <ComboBox x:Name="tpl" HorizontalAlignment="Stretch" Height="34"/>
    <TextBlock x:Name="tplHint" Style="{StaticResource DlgSub}" Margin="0,5,0,0"/>
    <TextBlock Style="{StaticResource DlgLbl}" Text="API KEY"/>
    <Grid>
      <PasswordBox x:Name="keyBox" Height="34" Background="#2d2d2d" Foreground="#f2f2f2"
                   BorderBrush="#4a4a4a" CaretBrush="#f2f2f2" BorderThickness="1"
                   Padding="8,6" VerticalContentAlignment="Center"/>
      <TextBox x:Name="keyText" Height="34" Visibility="Collapsed" VerticalContentAlignment="Center"/>
    </Grid>
    <CheckBox x:Name="showKey" Content="显示 key 明文" Foreground="#9d9d9d" Margin="0,8,0,0"/>
    <CheckBox x:Name="swLlm" Content="勾入整理链（模板提供整理模型才可用）" Margin="0,16,0,0"/>
    <CheckBox x:Name="swAsr" Content="勾入识别链（模板提供识别模型才可用）" Margin="0,8,0,0"/>
    <TextBlock Style="{StaticResource DlgSub}" Margin="0,12,0,0"
               Text="已有同名平台 = 参数吸附回模板固定值，key 留空则保留现值、勾选不变（换 key 续用）。"/>
    <StackPanel Orientation="Horizontal" HorizontalAlignment="Right" Margin="0,20,0,0">
      <Button x:Name="cancelBtn" Content="取消" Padding="18,6" Margin="0,0,10,0"/>
      <Button x:Name="okBtn" Content="添加" Style="{StaticResource AccentBtn}"/>
    </StackPanel>
  </StackPanel>
</Window>
'@

function Update-PresetDialogTpl {
    # 模板下拉联动：副标题（地址/角色摘要）+ 勾链开关灵敏度（模板无该角色即失灵，
    # 同 Linux PresetAddDialog._on_tpl）
    $d = $Script:PresetDlg
    if ($null -eq $d) { return }
    $tpl = $d.FindName("tpl")
    if ($null -eq $tpl -or $null -eq $tpl.SelectedItem) { return }
    $name = [string]$tpl.SelectedItem
    $t = if ($Script:PlatformPresets.Contains($name)) { $Script:PlatformPresets[$name] } else { $null }
    if ($t) {
        $roles = @()
        if (([string]$t.llm_model).Trim() -ne "") { $roles += "整理 $($t.llm_model)" }
        if (([string]$t.asr_model).Trim() -ne "") { $roles += "识别 $($t.asr_model)" }
        $d.FindName("tplHint").Text = ([string]$t.url).Trim() +
            $(if ($roles.Count -gt 0) { "　·　" + ($roles -join " / ") } else { "" })
    } else {
        $d.FindName("tplHint").Text = "空白平台：参数待手填（原「新增平台」行为）"
    }
    foreach ($pair in @(@($d.FindName("swLlm"), "llm_model"), @($d.FindName("swAsr"), "asr_model"))) {
        $has = ($null -ne $t) -and (([string]$t.($pair[1])).Trim() -ne "")
        $pair[0].IsEnabled = $has
        $pair[0].IsChecked = $has
    }
}

function New-PresetDialog {
    # 构建平台模板对话框并挂好事件（不显示）。返回窗口。
    $Script:PresetDlg = [System.Windows.Markup.XamlReader]::Parse($PresetDlgXaml)
    $Script:PresetDlg.Resources.MergedDictionaries.Add($win.Resources)
    # 深色标题栏（同主窗：DWMWA_USE_IMMERSIVE_DARK_MODE，旧 build 19 新 build 20 双发）
    $Script:PresetDlg.Add_SourceInitialized({
        try {
            $h = (New-Object System.Windows.Interop.WindowInteropHelper($Script:PresetDlg)).Handle
            $one = [System.Int32]1
            $null = [Win32.Dwm]::DwmSetWindowAttribute($h, 20, [ref]$one, 4)
            $null = [Win32.Dwm]::DwmSetWindowAttribute($h, 19, [ref]$one, 4)
        } catch { }
    })
    $tpl = $Script:PresetDlg.FindName("tpl")
    foreach ($n in ((Get-PresetNames) + @("空白平台"))) { [void]$tpl.Items.Add($n) }
    $tpl.Add_SelectionChanged({ Update-PresetDialogTpl })
    $Script:PresetDlg.FindName("showKey").Add_Checked({
        $Script:PresetDlg.FindName("keyText").Text = $Script:PresetDlg.FindName("keyBox").Password
        $Script:PresetDlg.FindName("keyBox").Visibility = "Collapsed"
        $Script:PresetDlg.FindName("keyText").Visibility = "Visible"
    })
    $Script:PresetDlg.FindName("showKey").Add_Unchecked({
        $Script:PresetDlg.FindName("keyBox").Password = $Script:PresetDlg.FindName("keyText").Text
        $Script:PresetDlg.FindName("keyText").Visibility = "Collapsed"
        $Script:PresetDlg.FindName("keyBox").Visibility = "Visible"
    })
    $Script:PresetDlg.FindName("cancelBtn").Add_Click({ $Script:PresetDlg.Close() })
    $Script:PresetDlg.FindName("okBtn").Add_Click({
        $d = $Script:PresetDlg
        if ($d.FindName("showKey").IsChecked) { $key = $d.FindName("keyText").Text }
        else { $key = $d.FindName("keyBox").Password }
        $res = Invoke-PresetApply $Script:Rows $Script:SelLlm $Script:SelAsr `
            ([string]$d.FindName("tpl").SelectedItem) $key `
            ([bool]$d.FindName("swLlm").IsChecked) ([bool]$d.FindName("swAsr").IsChecked)
        if ($res.created) {
            # 平台卡化：新卡/吸附改值都全量重建（PSCustomObject 无变更通知）
            Rebuild-PlatformCards
        }
        $null = Save-All $res.msg
        $d.Close()
    })
    $tpl.SelectedIndex = 0
    return $Script:PresetDlg
}

function Show-PresetAddDialog {
    [void](New-PresetDialog).ShowDialog()
}

# 「＋新增平台」→ 平台模板对话框（2026-12-24 主人拍板；「空白平台」选项内含原
# 直加行为）。删除/连接检测/上下移已随 DataGrid 撤除进各平台卡头（见页3 卡构建段）；
# 页底「关闭」钮随 12-24 主人令撤除（=右上角系统 ✕ 等价冗余，Linux 同款亦无）
$win.FindName("addBtn").Add_Click({ Show-PresetAddDialog })
# 关窗保存只在真使用时挂——AutoSaveTest 的 Close() 会触发 Closing，彼时探针
# 路径已还原为真路径而内存还是探针状态，实测把探针数据写进真清单（2026-12-21
# 污染事故根因；恢复过程见 WINDOWS §9 四轮条目）
if (-not $AutoSaveTest -and -not $ProbeDlg) {
    # ProbeDlg 探针关窗走 exit，不挂关窗保存（探针状态写真清单=污染重演，
    # 2026-12-21 AutoSaveTest 事故同款防线）
    $win.Add_Closing({ Save-All "关窗保存" | Out-Null })
}
$win.Add_SourceInitialized({
    # Win11 深色标题栏（主人黑色系拍板；DWMWA_USE_IMMERSIVE_DARK_MODE，旧
    # build 走 19 新 build 走 20，两发都打）
    try {
        $h = (New-Object System.Windows.Interop.WindowInteropHelper($win)).Handle
        $one = [System.Int32]1
        $null = [Win32.Dwm]::DwmSetWindowAttribute($h, 20, [ref]$one, 4)
        $null = [Win32.Dwm]::DwmSetWindowAttribute($h, 19, [ref]$one, 4)
    } catch { }
})

# ---- 加载数据（探针自检路径跳过，由 AutoSaveTest 自行播种）----
if (-not $AutoSaveTest) {
    Load-All
    Populate-Grid
    Rebuild-PlatformCards
    Sync-CloudUi
    Sync-VoiceEditorUi
    Sync-RerankEndpointUi
    Sync-AsrEndpointUi
    $Script:LocalStatusTimer.Start()
    # 测试钩子：LINGXI_CONFIG_TAB=1 逐键重排 / 2 语音 / 3 模型配置 直开对应
    # 页（截图目检用，无副作用）；LINGXI_CONFIG_EXPAND=1 首张平台卡展开
    # （页3 卡片目检用，同口径）
    $tabNo = 0
    if ([int]::TryParse("$($env:LINGXI_CONFIG_TAB)", [ref]$tabNo) -and
        $tabNo -ge 1 -and $tabNo -le 3) {
        $win.FindName("tabs").SelectedIndex = $tabNo - 1
    }
    $exp = 0
    if ([int]::TryParse("$($env:LINGXI_CONFIG_EXPAND)", [ref]$exp) -and $exp -eq 1 -and
        $Script:Cards.Count -gt 0) {
        $c0 = $Script:Cards[0]
        $c0.flds.Visibility = "Visible"
        $c0.chev.Content = "" + [char]0xE70E
    }
    $win.Add_Loaded({
        Update-LocalStatus
        Update-AsrLocalStatus
        # 后台 pythonw 拉起受 Windows 前台锁：窗口会开在当前全屏应用后面
        # （2026-12-21 主人实机「点击出不来」的根因），Loaded 后短暂置顶
        # 抢前再归还，任务栏橙闪变成真到前台
        $win.Dispatcher.BeginInvoke([action] {
            $win.Topmost = $true
            $win.Activate()
            $win.Topmost = $false
        }) | Out-Null
    })
}

# ---- 无 UI 自动保存验证：探针文件播种 → 改行对象 → 存 → 回读断言 ----
if ($AutoSaveTest) {
    # 先切全部探针路径再动 UI：任何保存都必须落探针文件，真 conf 不许被测试触碰
    $origL = $Script:LlmChainPath; $origA = $Script:AsrChainPath
    $origR = $Script:RegistryPath; $origV = $Script:VoiceJsonPath
    $Script:LlmChainPath = Join-Path $env:TEMP "lingxi-at-llm.conf"
    $Script:AsrChainPath = Join-Path $env:TEMP "lingxi-at-asr.conf"
    $Script:RegistryPath = Join-Path $env:TEMP "lingxi-at-reg.conf"
    $Script:VoiceJsonPath = Join-Path $env:TEMP "lingxi-at-voice.json"
    foreach ($f in @($Script:LlmChainPath, $Script:AsrChainPath, $Script:RegistryPath, $Script:VoiceJsonPath)) {
        if (Test-Path $f) { Remove-Item $f -Force }
    }
    Save-ConfFile $Script:LlmChainPath @(
        @{ name = "MiMo"; url = "https://a.example/v1/chat/completions"; model = "m1"; key = "k1"; timeout = "10000"; extra = '{"thinking":{"type":"disabled"}}' },
        @{ name = "DeepSeek"; url = "https://b.example/chat/completions"; model = "m2"; key = "k2"; timeout = ""; extra = "" }
    ) $LlmChainHeaderLines
    Save-ConfFile $Script:AsrChainPath @(
        @{ name = "MiMo"; url = "https://a.example/v1/chat/completions"; model = "asr1"; key = "k1"; timeout = "6000"; extra = "" }
    ) $AsrChainHeaderLines
    Load-All
    Populate-Grid
    Sync-CloudUi
    # ① 迁移合并：MiMo 一行带双角色；勾选态=原链
    $ok = ($Script:Registry.Count -eq 2) -and
          ($Script:Registry[0].name -eq "MiMo") -and ($Script:Registry[0].llm_model -eq "m1") -and
          ($Script:Registry[0].asr_model -eq "asr1") -and ($Script:Registry[0].asr_timeout -eq "6000") -and
          ($Script:SelLlm.Count -eq 2) -and ($Script:SelAsr.Count -eq 1)
    # ② 行对象改值 → 自动保存 → 清单+链同步落盘
    $row = $Script:Rows[1]
    $row.llm_model = "probe-model"
    $row.key = "probe-key-123"
    $saved = Save-All "autosave-probe"
    $reg2 = Read-ConfFile $Script:RegistryPath
    $llm2 = Read-ConfFile $Script:LlmChainPath
    $asr2 = Read-ConfFile $Script:AsrChainPath
    $ok = $ok -and $saved -and
          ($reg2.Count -eq 2) -and ($reg2[1].llm_model -eq "probe-model") -and ($reg2[1].key -eq "probe-key-123") -and
          ($reg2[0].asr_model -eq "asr1") -and
          ($llm2.Count -eq 2) -and ($llm2[0].name -eq "MiMo") -and ($llm2[1].model -eq "probe-model") -and
          ($asr2.Count -eq 1) -and ($asr2[0].model -eq "asr1")
    # ③ 排序 + 移出 → 链重生成
    Move-Sel $Script:SelLlm 1 0
    $Script:SelLlm.Remove("MiMo")
    $null = Save-All "reorder-probe"
    $llm3 = Read-ConfFile $Script:LlmChainPath
    $ok = $ok -and ($llm3.Count -eq 1) -and ($llm3[0].name -eq "DeepSeek")
    # ③b 卡片行真点击路径（2026-12-24 晚令卡化轮）：RaiseEvent 模拟真点击
    # （卡上 ▲/▼/✕ 与候选菜单项），断言勾选序、链文件与卡片三方同步。
    # 现状态：SelLlm=[DeepSeek]、SelAsr=[MiMo]；给 DeepSeek 补识别模型入识别链
    $Script:Rows[1].asr_model = "asr2"
    [void]$Script:SelAsr.Add("DeepSeek")
    $null = Save-All "probe-chain-cards"
    Rebuild-ChainCards "asr"; Rebuild-ChainCards "llm"
    $cards = $Script:ChainCards["asr"]
    $ok3b = ($cards.Count -eq 2) -and
            ($cards[0].ttl.Text -eq "MiMo") -and
            ($cards[0].sub.Text -eq "识别 asr1 · 超时 6000ms") -and
            ($cards[1].ttl.Text -eq "DeepSeek") -and
            ($cards[1].sub.Text -eq "识别 asr2") -and
            (($Script:ChainCards["llm"] | ForEach-Object { $_.ttl.Text }) -join "," -eq "DeepSeek")
    $click = { param($ctrl) $ctrl.RaiseEvent((New-Object System.Windows.RoutedEventArgs([System.Windows.Controls.Button]::ClickEvent))) }
    & $click $cards[1].border.FindName("bUp")     # 末行上移 → [DeepSeek,MiMo]
    $asr4 = Read-ConfFile $Script:AsrChainPath
    $ok3b = $ok3b -and ((@($Script:SelAsr) -join ",") -eq "DeepSeek,MiMo") -and
            ($asr4.Count -eq 2) -and ($asr4[0].name -eq "DeepSeek") -and
            ($Script:ChainCards["asr"][0].ttl.Text -eq "DeepSeek")
    & $click $Script:ChainCards["asr"][0].border.FindName("bUp")   # 首行上移=越界不动
    $ok3b = $ok3b -and ((@($Script:SelAsr) -join ",") -eq "DeepSeek,MiMo")
    & $click $Script:ChainCards["asr"][0].border.FindName("bDown") # 下移回原序
    $ok3b = $ok3b -and ((@($Script:SelAsr) -join ",") -eq "MiMo,DeepSeek")
    & $click $Script:ChainCards["asr"][1].border.FindName("bDel")  # 移出 DeepSeek
    $asr5 = Read-ConfFile $Script:AsrChainPath
    $ok3b = $ok3b -and ((@($Script:SelAsr) -join ",") -eq "MiMo") -and
            ($asr5.Count -eq 1) -and ($Script:ChainCards["asr"].Count -eq 1)
    # 候选菜单真点击：识别候选=[DeepSeek]（带 asr2、未勾）→ 菜单项勾回；
    # 整理侧候选=[MiMo]（m1、未勾）→ 勾入并卡上 ▲ 提到首
    $menuA = New-ChainCandidateMenu "asr"
    $ok3b = $ok3b -and ($menuA.Items.Count -eq 1)
    $menuA.Items[0].RaiseEvent((New-Object System.Windows.RoutedEventArgs([System.Windows.Controls.MenuItem]::ClickEvent)))
    $ok3b = $ok3b -and ((@($Script:SelAsr) -join ",") -eq "MiMo,DeepSeek")
    $menuL = New-ChainCandidateMenu "llm"
    $ok3b = $ok3b -and ($menuL.Items.Count -eq 1)
    $menuL.Items[0].RaiseEvent((New-Object System.Windows.RoutedEventArgs([System.Windows.Controls.MenuItem]::ClickEvent)))
    $ok3b = $ok3b -and ((@($Script:SelLlm) -join ",") -eq "DeepSeek,MiMo")
    & $click $Script:ChainCards["llm"][1].border.FindName("bUp")   # 整理卡 MiMo 提首
    $llm6 = Read-ConfFile $Script:LlmChainPath
    $ok3b = $ok3b -and ((@($Script:SelLlm) -join ",") -eq "MiMo,DeepSeek") -and
            ($llm6.Count -eq 2) -and ($llm6[0].name -eq "MiMo")
    $ok = $ok -and $ok3b
    # ④ voice.json 回读（探针路径）+ local_asr 开关（2026-12-22 拍板）：
    #    写开关不影响 model；切模型保留开关现值
    Write-VoiceJsonFlag $true
    Write-VoiceJson "C:\models\probe-whisper.bin"
    $vOk = ((Read-VoiceJson) -eq "C:\models\probe-whisper.bin") -and
           ((Read-VoiceJsonFlag) -eq $true)
    Write-VoiceJsonFlag $false
    $vOk = $vOk -and (((Read-VoiceJson) -eq "C:\models\probe-whisper.bin") -and
                      ((Read-VoiceJsonFlag) -eq $false))
    # ⑤ 外部修改守卫：外部晚于基线 2s 写清单 → 再保存应被拒（不覆盖外部新值）
    Start-Sleep -Seconds 3
    [System.IO.File]::WriteAllText($Script:RegistryPath, "# external write`n[X]`n整理模型 = x", [System.Text.Encoding]::UTF8)
    $rejected = -not (Save-All "external-probe")
    $keptExternal = ((Get-Content $Script:RegistryPath -Raw -Encoding UTF8) -match "external write")
    foreach ($f in @($Script:LlmChainPath, $Script:AsrChainPath, $Script:RegistryPath, $Script:VoiceJsonPath)) {
        if (Test-Path $f) { Remove-Item $f -Force }
    }
    $Script:LlmChainPath = $origL; $Script:AsrChainPath = $origA
    $Script:RegistryPath = $origR; $Script:VoiceJsonPath = $origV
    if ($ok -and $vOk -and $rejected -and $keptExternal) {
        Write-Host "AutoSaveTest: PASS（迁移合并 + 清单保存 + 双链生成 + 排序/移出 + 卡片行真点击 + voice.json + 外部守卫）"; $win.Close(); exit 0
    }
    Write-Host "AutoSaveTest: FAIL（reg=$ok vjson=$vOk rejected=$rejected keptExternal=$keptExternal chainCards=$ok3b）"; $win.Close(); exit 1
}

# ---- 无 UI 平台模板对话框探针：构建不显示，核四项下拉 + 副标题/开关联动 +
#      语音页（编号撤除/云端链卡片行/候选菜单/本地状态端点组；12-24 主人令，
#      同日晚卡化轮改断言）
#      （同 Linux 无头探针口径；XAML 语法错在此即炸，不必实机开）----
if ($ProbeDlg) {
    $okD = $true
    try {
        $null = New-PresetDialog
        $d = $Script:PresetDlg
        $okD = $okD -and ($d.FindName("tpl").Items.Count -eq 4)
        $d.FindName("tpl").SelectedIndex = 0   # MiMo Coding Plan
        $okD = $okD -and ($d.FindName("swLlm").IsEnabled) -and ($d.FindName("swLlm").IsChecked) -and
               ($d.FindName("swAsr").IsEnabled) -and ($d.FindName("swAsr").IsChecked) -and
               ($d.FindName("tplHint").Text -like "*token-plan-cn.xiaomimimo.com*") -and
               ($d.FindName("tplHint").Text -like "*mimo-v2.5-asr*")
        $d.FindName("tpl").SelectedIndex = 1   # GLM Coding Plan（无识别角色 → 识别开关失灵）
        $okD = $okD -and ($d.FindName("swLlm").IsEnabled) -and
               (-not $d.FindName("swAsr").IsEnabled) -and (-not $d.FindName("swAsr").IsChecked) -and
               ($d.FindName("tplHint").Text -like "*bigmodel.cn*")
        $d.FindName("tpl").SelectedIndex = 2   # DeepSeek
        $okD = $okD -and ($d.FindName("swLlm").IsEnabled) -and (-not $d.FindName("swAsr").IsEnabled)
        $d.FindName("tpl").SelectedIndex = 3   # 空白平台
        $okD = $okD -and (-not $d.FindName("swLlm").IsEnabled) -and (-not $d.FindName("swAsr").IsEnabled) -and
               ($d.FindName("tplHint").Text -like "*空白平台*")
        # 页1 逐键重排（12-24 对齐+自动识别轮）：端点字段已填 + 状态行出结果 +
        # 模型/PID 只读自动识别框有值 + 旧开关按钮确已撤
        $okD = $okD -and ($null -ne $win.FindName("rerankUrl")) -and
               ($null -ne $win.FindName("rerankTimeoutDec")) -and
               ($null -eq $win.FindName("rerankToggle")) -and
               ((([string]$win.FindName("rerankUrl").Text)).Trim() -ne "") -and
               ($win.FindName("rerankTimeout").Text -match '^\d+$')
        $okD = $okD -and ($win.FindName("rerankModel").IsReadOnly) -and
               ($win.FindName("rerankPid").IsReadOnly)
        Update-LocalStatus
        $okD = $okD -and ((($win.FindName("rerankTitle").Text) -like "*运行中") -or
                          (($win.FindName("rerankTitle").Text) -like "*未运行")) -and
               ((([string]$win.FindName("rerankModel").Text)).Trim() -ne "") -and
               ((([string]$win.FindName("rerankPid").Text)).Trim() -ne "")
        # 页3 模型配置（2026-12-24 卡化+本地模型撤除轮）：本地组五控件、grid、
        # 页底「关闭」钮确已撤（FindName=null），平台卡容器与新增钮在位
        $okD = $okD -and ($null -eq $win.FindName("localLlamaBtn")) -and
               ($null -eq $win.FindName("whisperCombo")) -and
               ($null -eq $win.FindName("whisperBrowse")) -and
               ($null -eq $win.FindName("localWhisperBtn")) -and
               ($null -eq $win.FindName("grid")) -and
               ($null -eq $win.FindName("closeBtn")) -and
               ($null -ne $win.FindName("platformList")) -and
               ($null -ne $win.FindName("addBtn"))
        # 语音页（12-24 主人令）：编号撤除；卡题「语音识别」；同日晚令卡化轮=
        # 云端链改页3 同款卡片行（两容器/两钮/两分隔线在位、卡片数=勾选数、
        # 题=平台名对得上清单、副题「{识别|整理} 模型」起头、行内三钮 Tag 齐、
        # 候选菜单项数=候选数）；旧十一控件撤除；本地端点组与折叠联动
        $okD = $okD -and ((($win.FindName("asrTitle").Text) +
                           ($win.FindName("commitTitle").Text)) -notmatch "[①②③]")
        $okD = $okD -and (($win.FindName("asrTitle").Text) -eq "语音识别")
        $okD = $okD -and (([string]$win.FindName("cleanupTitle").Text) -eq "语音输入整理（口语转书面）")
        $okD = $okD -and ($null -ne $win.FindName("asrCloudList")) -and
               ($null -ne $win.FindName("llmCloudList")) -and
               ($null -ne $win.FindName("btnAsrAddModel")) -and
               ($null -ne $win.FindName("btnLlmAddModel")) -and
               ($null -ne $win.FindName("asrCloudSep")) -and
               ($null -ne $win.FindName("llmCloudSep"))
        foreach ($old in @("lstAsr", "lstCleanup", "poolCleanup", "btnAsrAdd", "btnAsrUp",
                           "btnAsrDown", "btnAsrDel", "btnCleanupAdd", "btnCleanupDel",
                           "btnCleanupUp", "btnCleanupDown", "poolAsr", "btnAsrAdd",
                           "asrLocalDetail", "asrCombo")) {
            $okD = $okD -and ($null -eq $win.FindName($old))
        }
        foreach ($role in @("asr", "llm")) {
            $cards = $Script:ChainCards[$role]
            $sel = if ($role -eq "asr") { $Script:SelAsr } else { $Script:SelLlm }
            $okD = $okD -and ($cards.Count -eq $sel.Count)
            $zh = $Script:ChainRoles[$role].label
            foreach ($c in $cards) {
                $p = Find-Platform ([string]$c.nm)
                $okD = $okD -and ($null -ne $p) -and
                       (($c.ttl.Text) -eq (([string]$c.nm).Trim())) -and
                       (([string]$c.sub.Text).StartsWith("$zh " + ([string]$p.($Script:ChainRoles[$role].model)).Trim()))
                foreach ($bn in @("bDel", "bUp", "bDown")) {
                    $b0 = $c.border.FindName($bn)
                    $okD = $okD -and ($null -ne $b0) -and ($null -ne $b0.Tag) -and
                           ((([string]$b0.ToolTip)).Length -gt 0)
                }
            }
            $cands = Get-ChainCandidates $role
            $menu = New-ChainCandidateMenu $role
            $want = if ($cands.Count -eq 0) { 1 } else { $cands.Count }
            $okD = $okD -and ($menu.Items.Count -eq $want)
        }
        $okD = $okD -and ($null -ne $win.FindName("asrLocalTitle")) -and
               ($null -ne $win.FindName("asrLocalRows")) -and
               ($null -ne $win.FindName("asrLocalUrl")) -and
               ($null -ne $win.FindName("asrLocalModel")) -and
               ($null -ne $win.FindName("asrLocalPid")) -and
               ($null -ne $win.FindName("asrLocalTimeout")) -and
               ($null -ne $win.FindName("asrTimeoutDec")) -and
               ($null -ne $win.FindName("asrTimeoutInc")) -and
               ($win.FindName("asrLocalPid").IsReadOnly) -and
               ($win.FindName("asrLocalModel").IsReadOnly) -and
               ((([string]$win.FindName("asrLocalUrl").Text)).Trim() -ne "") -and
               (([string]$win.FindName("asrLocalTimeout").Text) -match '^\d+$')
        Update-AsrLocalStatus
        $asrT = [string]$win.FindName("asrLocalTitle").Text
        $rowsV = [string]$win.FindName("asrLocalRows").Visibility
        $okD = $okD -and ((($asrT -like "*运行中") -and ($rowsV -eq "Visible")) -or
               ((($asrT -like "*未运行") -or ($asrT -like "*地址无效")) -and ($rowsV -eq "Collapsed")))
        # 折叠头开合状态机：手动翻转后 Update 不回摆（运行态未变），箭头随开合刷新
        $open0 = $Script:AsrLocalOpen
        Set-AsrLocalRows (-not $open0)
        $okD = $okD -and (([string]$win.FindName("asrLocalRows").Visibility) -ne $rowsV)
        Update-AsrLocalStatus
        $asrT2 = [string]$win.FindName("asrLocalTitle").Text
        $okD = $okD -and ((($open0 -and $asrT2.StartsWith("▸")) -or
                          ((-not $open0) -and $asrT2.StartsWith("▾"))))
        Set-AsrLocalRows $open0
        # 卡编辑回写核（纯内存不碰盘）：播种行对象→建卡→改字段断言行对象回写+
        # 副题刷新+KEY 眼睛互切（保存去抖 timer 探针退出前掐掉=真清单零风险；
        # ProbeDlg 前段已 Load-All 真数据，断言对象取播种行的卡=末张）
        $seedIdx = $Script:Rows.Count
        [void]$Script:Rows.Add([PSCustomObject]@{
            name = "探针A"; llm_model = "m1"; llm_timeout = "1000"
            asr_model = "a1"; asr_timeout = "2000"
            url = "https://x.example/v1/chat/completions"; key = "k1"; extra = "" })
        Rebuild-PlatformCards
        $okD = $okD -and ($Script:Cards.Count -eq ($seedIdx + 1))
        $c0 = $Script:Cards[$seedIdx]
        $okD = $okD -and ($c0.ttl.Text -eq "探针A") -and
               ($c0.sub.Text -eq "整理 m1 · 识别 a1") -and
               ($c0.keyPw.Password -eq "k1")
        $nm = $c0.border.FindName("f_name"); $nm.Text = "改名探针"
        $okD = $okD -and (([string]$c0.row.name) -eq "改名探针") -and ($c0.ttl.Text -eq "改名探针")
        $lm = $c0.border.FindName("f_llm"); $lm.Text = "probe-llm"
        $okD = $okD -and (([string]$c0.row.llm_model) -eq "probe-llm") -and
               ($c0.sub.Text -eq "整理 probe-llm · 识别 a1")
        $c0.keyPw.Password = "probe-key"
        $okD = $okD -and (([string]$c0.row.key) -eq "probe-key")
        $eye = $c0.border.FindName("f_eye")
        $eye.RaiseEvent((New-Object System.Windows.RoutedEventArgs([System.Windows.Controls.Button]::ClickEvent)))
        $kt = $c0.border.FindName("f_keyT")
        $okD = $okD -and ($kt.Visibility -eq "Visible") -and ($kt.Text -eq "probe-key") -and
               ($c0.keyPw.Visibility -eq "Collapsed")
        $kt.Text = "probe-key-2"
        $okD = $okD -and (([string]$c0.row.key) -eq "probe-key-2")
        $Script:CardSaveTimer.Stop()
    } catch {
        Write-Host "ProbeDlg: FAIL（$($_.Exception.Message)）"; $win.Close(); exit 1
    }
    if ($okD) { Write-Host "ProbeDlg: PASS（四模板下拉联动 + 页1 端点字段/状态行/开关撤除 + 页3 卡化/本地撤除 + 语音页编号撤除/云端链卡片行/候选菜单/本地折叠端点组）"; $win.Close(); exit 0 }
    Write-Host "ProbeDlg: FAIL"; $win.Close(); exit 1
}

[void]$win.ShowDialog()
