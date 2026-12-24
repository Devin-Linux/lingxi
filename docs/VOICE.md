# 语音输入

> 目标：**按左 Ctrl 双击说话 → 识别 → 整理 → 直接上屏**（2026-12-24 主人拍板
> 两端缺省反转为直投：编辑窗确认制转可选——调试期可查看/调整识别内容，功能
> 成熟后日常直投；conf 显式「语音编辑窗 = 1」开回弹可编辑窗，Enter=上屏到
> 当时前台、Esc=取消。两端图形开关写同一把钥匙：win 配置编辑器「语音」页③；
> Linux=「灵犀输入法设置」语音页③，2026-12-24 起）。
> 本地运行为主（whisper + 4B），云端链可配：整理走 `cloud-llm.conf`、>60s 转写
> 直走云端（均见 §3），云端失败静默回退本地，不弹错。
> 安装是用户级的（`~/.local/share/lingxi/voice`），不需要 sudo，也不新增系统包；
> 不修改/重启正在运行的 llama-server。

## 1. 使用

| 操作 | 行为 |
|---|---|
| 任意态 `左Ctrl` **双击**（或 Linux 自定义键 `VoiceHotkey`，缺省空=不启用；win 侧仅双击左 Ctrl，无自定义键接线） | 空闲时开始录音；录音中单击左 Ctrl 结束并识别；**识别/整理/确认中单击不取消**、普通键放行（2026-12-21 win 定案，2026-12-22 Linux addon 对齐销案：静音自动停后 processing 是说话间隙常态，误碰 Ctrl 会整段丢弃刚说的话；取消走 Esc——确认中归编辑窗 Esc）；A24（2026-12-08 主人拍板）：点按版实机易误触改双击、同日改键右 Alt→左 Ctrl（Alt 系高冲突），两端同款同窗，**双击窗宽=input.conf「语音双击毫秒」两端可调**（缺省 500，0=禁开录；Linux 重启 fcitx5 生效） |
| `F9` | **语音编辑**：把上一段上屏全文交给 LLM，口述改法后原地替换（详见下方"语音编辑"）；语音会话中 F9 与触发键同效（结束/取消） |
| Ctrl 点按/双击判定 | 按下→**单独抬起**才算一次干净点按；期间夹其他键（Ctrl 组合）作废且打断连击对；长按自动重复不刷新记账（Win32 repeatCount 首按=1，过滤须 `>1`）。500ms 内两次干净点按=双击开录。Word/Wine、部分编辑器会吃掉 `Alt+Space`（窗口菜单惯例），`Ctrl+Alt+V` 撞"选择性粘贴"——正因撞键，A25（2026-12-10）硬编码备用键撤除、改 `VoiceHotkey` 自定义（缺省空=不启用）。addon 配置 `VoiceCtrlDouble=false` 可关；**纯修饰键转发存在宿主差异**（Shift 可达而 Ctrl 在个别窗口零转发） |
| `Esc` | 录音/识别中取消，不上屏；**编辑窗确认中 Esc 归编辑窗**（丢弃未确认文本） |
| 静音自动停 | **A24 新增，2026-12-22 起两端现役**：说话之后的连续静音达 **2000ms**（两端同款缺省；input.conf「语音静音停毫秒」可调，0=关；env `LINGXI_VOICE_SILENCE_STOP_MS` 显式设置优先——win 拉起注入 2000 不受影响）自动结束录音进入识别——说完即停不必再按键；**没开口永不自动停**（触发后先想再说不误停），且开口须累计 ≥150ms 才武装判停（2026-12-21 修复轮：单块声响/点击不再触发 2s 误停）；阈值 `LINGXI_VOICE_SILENCE_RMS`（默认 0.012） |
| 录音上限 | 默认 180 秒，到时自动结束并识别（`LINGXI_VOICE_MAX_MS`，封顶 230s）；**超 60 秒的录音最终转写直接走云端 ASR**（平台无显式时长上限，唯一硬限 Base64≤10MB，16k mono WAV ≈234s 触顶）；60 秒以内先打本地 whisper（**本地识别默认关**——2026-12-22 拍板：未开启/未起服即全程云端链，云端并非仅兜底） |
| 状态显示 | **悬浮胶囊（A29，2026-12-23 主人拍板「设计整合与 Windows 端保持一致」，形态对齐 win `_VoiceCapsule` 12-21 收敛版）**（底部居中，距底 80px，近黑平涂 `#1C1C1E`、主文本 `#E7E5E5`、副文本 `#98989E`、波形条 `#D8D8DC`、错误红 `#FF6B6B` 唯一功能色）：录音=话筒圆钮（呼吸）+「正在听…」+滚动波形条+**已讲计时（win 12-21 同款：/上限已撤）**+「Esc 取消」（果冻形全圆端，高 46px）；整理=**纯文字卡**（12px 圆角：「识别中…」小字+转写大字折行 ≤3 行，宽 200–400 高自适应——**12-05 恒高单行拍板本轮撤除**，撤除记录见此；**尚无转写字的独占态=胶囊保持录音态几何不变、「识别中…」上下左右居中**〔2026-12-24 主人实机两轮拍板「先居中，再大小不要变」，撤同日早前收单行案〕）；**完成=即收无 ✓ 残留**（win「上屏文本本身即确认」同款，done 态已撤）；失败=✗ 红字卡 2s 自收；**确认=转编辑窗（胶囊即收）**。录音中点胶囊=停止并整理，错误卡点击=收起。**文本框零提示（A29 同轮主人拍板「直接语音胶囊就够了」）：面板在线（voice_watch 有订阅者，`panel` 标志随 start/stop/poll 下发，第一帧渲染前即拿到）时会话态 preedit 全让给胶囊**——win「胶囊缺席才回退候选窗浮标」的 Linux 同款；面板缺席（无扩展/classicui 环境）才回落 preedit 兜底：`● 录音中… 0:12/1:00（… 结束，Esc 取消）`（2026-12-22 起录音态只留状态不拼流式转写文字；partial 数据仍随 poll 下发供整理卡展示）。**win 侧（A27，2026-12-20；12-21 两轮收敛）=小型黑色悬浮胶囊**（独立自绘窗 `_VoiceCapsule`，黑色系主人偏好）：录音=话筒钮+呼吸圈+滚动波形条+已讲计时+「Esc 取消」；**处理=纯文字卡**（小字「识别中…」+转写 14px 大字折行 ≤3 行，高宽自适应，12-21 定案）；失败=`✗` 红字卡 2s 自收；**上屏完成即收窗、无 ✓ 残留**（上屏文本本身即确认）。透明：关 DWM 圆角（其亮边框沿窗口矩形会露方形框）、纯 region 裁形。残留修复：`_voice_stop` 曾无条件把「… 识别中」写进候选窗（无人收尾一直挂）——改为仅胶囊缺席才回退、收尾两窗都收。稳定性：布局/region/位置按「状态+文本+尺寸」变化才重设、显示器按会话冻结、内存 DC 整帧 BitBlt。胶囊数据=`level` 随 voice_poll 下发（0..1 归一 RMS，300ms 轮询）；胶囊不可用退化候选窗文字浮标；上屏注入 2s 排水窗内 VK_PACKET 直通不进组合（修英文段被自家拼音引擎吃字，真键不受影响） |
| 上屏 | **缺省直投**（2026-12-24 主人拍板两端缺省反转：识别整理完直接 commitString 上屏，Linux 直投路径切窗即取消=旧防错窗守卫）。**编辑窗确认制=可选**（conf 显式「语音编辑窗 = 1」开回；2026-12-22~23 曾两端现役）：server 拉起编辑窗助手 `lingxi-voice-editor`（GTK3；文本经 **stdin 管道**传入，不落盘不进 argv），可改字，**Enter=先隐窗还焦点、120ms 后确认，上屏到确认时刻的前台**（fcitx5 焦点 IC，Linux 无 win 的 SendInput 全局注入面；目标 IC 三级选取=焦点→确认中每拍记录的目标→最近非编辑窗，**编辑窗自身 IC 一律排除**——它自己是 GTK 客户端，隐窗/退场前会占住 mostRecent，首版实机文本因此进隐窗全无痕迹）；Shift+Enter=换行；**Esc=取消丢弃**；空文本 Enter=取消。页脚实时显示「Enter 上屏 → {焦点程序名}」（addon 随 poll 捎带、Wayland 拿不到窗口标题用程序名近似；窗口自定位 Wayland 不允许，由合成器摆位）。**助手缺失/启动失败/确认中崩溃均不静默**：缺失=回退直投；崩溃=明示错误「语音编辑窗已关闭，未上屏」。编辑窗在屏时语音触发互斥忽略；F9 语音编辑不走编辑窗（原地替换依赖原 IC surrounding text）。直投/确认上屏都保留：**缺省多行摊开上屏**（2026-11-22 主人实机验收）：整理输出含换行时按段摊开提交（首段立即、其余 40ms/段独立成帧——同帧多笔提交实测只有最后一笔落到应用），行间单独提交换行符（聊天框不触发发送——发送需要真实回车键，这里不发键）；应用不认换行符提交时退化为行拼接，内容仍完整。`input.conf` 写 `语音多行提交 = 0` 退回压平单行（同帧/整段多行的应用侧丢行实测见 USAGE §7b） |
| 上屏（win 前端） | **缺省直注入**（2026-12-24 主人拍板缺省反转；识别整理完 poll 取走文本即 SendInput 注入当时前台——录音/识别期间切窗文本进切换后的窗，主人拍板接受；**直注入失败兜底弹编辑窗带原文**+✗ 提示，无静默丢弃）。**编辑窗确认制=可选**（conf「语音编辑窗 = 1」或配置编辑器「语音」页③ 选「弹出编辑窗」；2026-12-21 主人提案，12-22~23 曾现役）：弹可编辑窗 `_VoiceEditor`（全仓首个可聚焦窗；系统默认输入法可改字），页脚实时显示「Enter 上屏 → 目标窗标题」（300ms 刷新，进错窗当场可见）；**Enter=上屏到当时前台**（先隐窗还焦点再注入，时序防焦点竞态）、Shift+Enter=换行、Esc=取消丢弃；页脚按钮可点（切到目标窗核对后点按钮即可）；注入前核对前台=页脚目标窗（不符先 force_front 拉回、拉不回不注入带原文重开，2026-12-21 修复轮补「进错窗」最后一条路径）；**空文本 Enter=取消**（不再假成功关窗）；取回文本 `\r\n` 归一 `\n` +「语音多行提交=0」压平后交窗（win 前端消费该开关）；换行注入=**Shift+Enter 真键序列**（2026-12-21 实测定案：记事本等经典 EDIT 控件不认 U+000A、裸 U+000D 在聊天框=回车发送，Shift+Enter 两头兼顾）；注入失败 ✗ 提示+窗保留改后重试（无静默丢弃路径）；编辑窗在屏时语音触发互斥忽略（与开关值解耦——`peek` 只读探测防在屏草稿被新会话覆盖）。**宽高自适应**（2026-12-24 重构：宽按最长行收紧、高由 EDIT 控件自报行数决定〔EM_GETLINECOUNT/EM_POSFROMCHAR——12-21 版折行量测在 scale=2 时二次缩放致行数低估一半+210 逻辑px 高度死上限，191 字会话实测裁字〕，上限=冻结工作区高 70%、超限才出滚动条、滑块走 DarkMode 主题匹配黑底；编辑中改字 EN_CHANGE 随内容长高/收回，底边锚定不跳动）。当日事故背景：切窗守卫弃 260 字 + 33 字注入进不收键的控制台无声丢失（AI_PLAN-WIN §6.6）。编辑窗初始化失败=直注入降级 |
| 学习/留存 | **语音文本不落盘**（2026-11-05 主人定案）：音频即用即删，文字也只过内存——审计日志与用户记忆对 voice/voice-edit 全跳过，不进个人选词学习；旧版曾入记忆（few-shot 参考段用），已停写并清存量；2026-12-21 起 WAV 全程内存直传（%TEMP% 只在 `LINGXI_VOICE_KEEP_WAV=1` 排障时落盘），取消/被接管的会话即时中止处理（已取消音频不再上传云端） |


**口述标点**（2026-11-02，规则层）：说话时直接说「逗号/句号/顿号/问号/
感叹号/冒号/分号/换行」，上屏文本自动换成对应符号（如"今天开会逗号讨论
新功能句号"→"今天开会，讨论新功能。"）；不过 LLM，`LINGXI_VOICE_DICT_PUNCT=0`
关闭。「换行符/软换行/自动换行/强制换行/换行键」等正文词不映射（前后搭配
守卫，2026-12-21 修复轮）。注意「换行」在多行摊开口径（缺省）下是真换行；
写 `语音多行提交 = 0`
后落成空格（win 前端同款消费：压平后交编辑窗）。

**常驻 ASR**（2026-11-02，里程碑 8；**2026-11-15 CLI 兜底退役**）：`lingxi-whisper-server`
whisper-server @ :9081（桌面开关「灵犀语音LLM」启停），语音转写 0.82s → **0.13s**，是唯一本地转写层；
服务挂掉/未启动时转写直接落云端识别链（`cloud-asr.conf`），不再起每次重加载
模型的 whisper-cli（主人拍板退役）。启停：桌面「灵犀语音LLM」双击弹
菜单，或 `scripts/start-whisper-server.sh`（`--stop` / `--status`）。
**2026-12-22 主人拍板「备而不用」**：云端识别质量已够日用，本地 whisper
**默认关闭不启用**（Linux 本就手动启停，桌面开关随用随开；win 侧 prewarm
自启在役不动）——本地转写降级为备用选项，开与不开只影响延迟/流量，
链路语义不变（未启动=自动落云端链）。

**语音编辑**（2026-11-03，里程碑 8 第二批；2026-11-06 N2 动作词表）：语音
上屏后不满意，按 **F9** 直接说改法（"改正式一点/改短点/列成条目"），LLM
按指令改写**上一段上屏全文**并**原地替换**（引擎 `deleteSurroundingText`
删旧 + `commitString` 落新）。对象与安全规则：

- **动作词表**（N2，2026-11-06）：高频口述动作命中固定规范化指令串，小
  模型输出更稳（未命中走自由指令，行为不变）。已收录：**更正式**（正式
  一点/书面化）、**更简短**（简洁一点/精简/缩短）、**更口语**（口语化/
  通俗一点）、**列表化**（分条/列条目）、**翻译成英文**、**翻译成中文**。
  否定式口述（"不要太正式"）不走词表，按自由指令处理。

- 改写对象 = 本输入框**上一次**的组合/语音上屏全文（改写成功后自动
  更新为改写结果，可连续改写）；单个标点不算；超过 1000 字暂不支持。
- **绝不破坏原文**：应用不支持 surrounding text（读不到也删不了）→ 桌面
  通知 + 不删不落新；光标前文本与改写对象不符（移过光标/删过字）→ 桌面
  通知"原文已变化，取消改写"。
- 改写失败（LLM 挂掉/结果不合格）**不回退原文**——明确报"语音改写失败，
  原文未动"；改写结果是 AI 产物，与普通语音同政策**不落盘**（
  source=voice-edit，2026-11-05 起审计日志/记忆均跳过）。
- 协议：`voice_start` 增 `mode:"edit"` + `target`；`F9` 可用 addon 配置
  `VoiceEditF9=false` 关闭。
- **静默整理档考察结论**（N2，2026-11-06）：对齐 Fluid Dictation 的
  "免指令自动去填充词"已由普通听写整理规则 1（删口头语/重复）实现，
  无需新增档位——现役管线即静默整理形态。

### 1.1 实时悬浮胶囊（A29，2026-12-23 对齐 win `_VoiceCapsule` 设计；V1.4 2026-11 初版）

按下热键后，kimpanel 扩展在**屏幕底部居中（距底 80px）**弹出近黑胶囊
（win 12-21 收敛版同款：近黑平涂底、灰白文本、错误红唯一功能色；需已应用
扩展补丁并注销重登；见 §2.1）：

- **录音**（果冻形全圆端，高 46px）：话筒圆钮（呼吸）+「正在听…」+
  16 根滚动波形条（新采样在最右、历史向左渐隐，滚动峰值归一，弱麦克风
  也满幅；波形区 ~109px，win ~106 逻辑px 同款）+ 已讲计时（win 12-21
  同款只显已讲）+「Esc 取消」提示。
- **整理**：收缩为纯文字卡（12px 圆角）：小字「识别中…」+ 转写大字折行
  ≤3 行（宽 200–400、高随行数自适应；12-05 恒高单行拍板本轮撤除——主人
  拍板与 win 设计整合一致），打字机逐字浮现（约每 2.2s 一段，
  `LINGXI_VOICE_PARTIAL_MS`，`0` 关实时文字）；尚无转写字的独占态=**胶囊
  保持录音态几何不变**（说完话瞬间零跳变）、「识别中…」上下左右居中
  （2026-12-24 主人实机两轮拍板「先居中，再大小不要变」——撤同日早前收
  单行案；首字打出即展开成转写卡）。
- **完成**：即收（win「上屏完成即收窗、无 ✓ 残留」同款——上屏文本本身
  即确认；编辑窗确认制下文本本来就在编辑窗过目）。
- **失败**：✗ + 原因红字卡，2s 自收（win 同款）。
- **点击**：录音中点胶囊 = 停止并整理（等同再按一次热键）；错误卡
  提示期点击 = 立即收起；其余时刻点击穿透。
- **文本框零提示**（A29 同轮拍板「直接语音胶囊就够了」）：面板在线
  （voice_watch 有订阅者）时会话态 preedit 全让给胶囊——win「胶囊缺席才
  回退候选窗浮标」同款；面板缺席（无扩展/classicui 环境）preedit 兜底
  （§1 状态显示行），语音功能不受影响。
- 胶囊由 `patches/voicePanel.js`（经 `apply-kimpanel-patch.sh` 装入扩展）
  订阅 server 的 `voice_watch` 事件流实现，除上述两下点击外纯展示层；
  断线自动重连，中途接入可恢复当前状态。超长转写（>78 字）文字卡内只
  显示末尾（上屏仍是全文）。

胶囊宽度=布局常量拼装（`_recW` ~372px：话筒 34+正在听 62+波形 109+
计时 32+提示 51+间距 40+内边距 32+余量 12，与 `_build`/CSS 一一同源，
行内加减内容须同步）。为何不用 `get_preferred_width` 自然宽：本环境
面板级测宽返回未套扩展 CSS 的默认主题节点宽（间距/内边距/行内文字宽
全缺）——A29 修复轮两连教训：首版估宽偏大留 ~100px 空白（2026-12-23
主人两端对比图「后面空了很多、不协调」），撤估宽改自然宽后又塌到 240
兜底、行内 label 压扁成点（12-22 截图「宽度又太小」打回），两向实测
均不可靠，唯常量与 CSS 同源可控。整理卡高按行数计算（全宽字 14.7px×
行高 21，估高只高不矮防裁字），错误卡单行按字符估宽；12-23 同轮字号/
间距/波形已按 win 比例上调（「正在听…」11.5pt〔加粗 12-22 按主人意见
撤〕、波形 16 根 ~109px〔win ~106 逻辑px〕、行距 10px、计时提亮）。
修复轮 3（12-22 截图）：行内小字号 label（计时/Esc）默认 FILL 对齐被
拉到行高、ClutterText 从顶部画字 → 偏高中线 ~4px，改 `y_align` 居中
（实测截图：话筒/正在听/波形均在 ±1px 内，唯计时+Esc 偏高 3.7px）。

语音模式会吞掉普通按键（防止录音时误输入），但放行 `Ctrl/Alt/Super` 组合键；
失焦/切走输入法会自动取消，避免把结果上屏到别的窗口。

## 2. 安装与检查

```bash
cd ~/lingxi

# CUDA 版（本机有 CUDA 13.1；默认 large-v3-turbo-q5_0，唯一本地形态）
bash scripts/install-voice.sh --cuda

bash scripts/install-voice.sh --check  # 只检查当前运行时/模型/录音后端
```

脚本做的事（不 sudo、不写系统目录）：

1. 下载 whisper.cpp 1.9.5 源码，用本机 `nvcc` 编译 CUDA 版到
   `~/.local/share/lingxi/voice/cuda`（不改 llama.cpp、不装系统包）；
2. 生成 `bin/whisper-cli-cuda` 包装脚本（自检/手工排障用；常驻链用
   `cuda/bin/whisper-server`，server 侧 CLI 兜底已于 2026-11-15 退役）；
3. 从 `hf-mirror.com` 下载 ggml 模型到 `~/.local/share/lingxi/voice/models/`；
4. 写 `voice.json`（现役消费字段=model），并用 1 秒静音自检。

> **CPU whisper 能力已整体移除**（2026-11-22 拍板，性价比差；`voice/pkg`
> 解包与 CPU 包装已删）——无 GPU/本地运行时不可用时，转写自动走云端识别链
> （`cloud-asr.conf`），无需本地运行时。

现役模型 `large-v3-turbo-q5_0`（`--model NAME` 可指向任意 ggml 模型文件）：

| `--model` | 大小 | 本机 CUDA 5s 语音 | 说明 |
|---|---|---|---|
| `large-v3-turbo-q5_0`（默认） | ~547MB | **~0.9s**（峰值 +1.0GB 显存） | 准确率最好，现役 |

换模型后重启 `lingxi-server`：

```bash
pkill -x lingxi-server   # addon 下次查询自动拉起
```

### 2.1 显存与输入法专用大模型

- **现状（2026-11-02 定局，见 AI_PLAN §3.3）**：35B 已退役，灵犀 LLM 用
  4B-Q4+MTP @ :8080（`scripts/start-llama-ab.sh` 管理；
  2026-11-03 起过 `scripts/gpu-gate.sh` 门槛——只认 4060 Ti 且显存 ≥4GiB，
  没插卡/显存不足不启动），
  whisper 用 CUDA `large-v3-turbo`；整卡约 3.5GiB（4B 3.1 + whisper 峰值 1.0）。
  回滚 35B：直接用桌面 Qwen3.6 开关（`~/models/Qwen3.6-35B-A3B.sh`，同 :8080）。
- 历史显存账（35B 时代，退役前）：Q3_K_XL（ncm12）占 ~12.4GiB，whisper 峰值
  再增 ~1.0GB，4060 Ti 16GB 只剩 ~2.6GiB——退役后 4B 形态整卡 ~3.5GiB（见上）。
- 启停菜单走机外「模型控制台」或 `scripts/start-llama-ab.sh menu`（`menu`
  子命令，约 3 秒就绪；桌面快捷方式已撤——12-24 入口收敛）；
  35B 走 Qwen3.6 桌面开关。
- 确认：`nvidia-smi` 看占用，`curl 127.0.0.1:8080/health` 看模型就绪。

### 2.2 Windows 侧本地 ASR（A24，2026-12-08 部署）

- **形态**：whisper.cpp Vulkan 核显版（AMD Radeon 860M iGPU；NPU 无 ggml
  后端不可用、CUDA 无 NVIDIA 不适用）。构建配方：whisper.cpp v1.9.6 源码 +
  MSVC 2022 BuildTools + CMake `-DGGML_VULKAN=ON` + LunarG Vulkan SDK
  （glslc/loader/headers；SDK Windows 版只有 GUI 安装器，headless 会被
  固定确认点卡死）。产物 6 件（whisper-server.exe + ggml*.dll + whisper.dll）
  部署 `%LOCALAPPDATA%\lingxi\voice\whisper\bin\`，模型
  `models\ggml-large-v3-turbo-q5_0.bin`（hf-mirror，与 Linux 同源同款）。
- **拉起**：两处共用同一幂等函数 `_ensure_whisper_server`（`GET /health`
  已通即跳过；参数与 Linux 同款 `-m 模型 --host 127.0.0.1 --port 9081 -l zh`，
  日志 `voice\whisper\whisper-server.log`）——①IME 引擎 prewarm 后台线程；
  ②开机自启（2026-12-08 拍板建）：HKCU Run 项 `LingxiWhisper` →
  pythonw 无窗执行 `%LOCALAPPDATA%\lingxi\voice\start-whisper.py`（launcher
  只做 import + 调 `_ensure_whisper_server`，参数/判定零漂移；拉起后本进程
  即退、whisper 常驻）。
  **自启门控（2026-12-22 主人第二拍板：默认关、备而不用，覆盖 12-08
  「常驻自启」与同日「win prewarm 自启不动」旧口径）**：两处拉起收进
  总开关 `local_asr`（voice.json 布尔，缺=关；env `LINGXI_VOICE_ASR_SERVER_URL`
  显式设置视为手动开启）——关=两处自启都不拉起、`_server_env` 也不注入
  ASR URL（转写直走云端识别链，零本地试探等待）；开=原行为恢复。
  开关 UI 入口已随 2026-12-24 撤页3 本地卡退出设置=Linux 同款（voice.json
  `local_asr` 归脚本/手改；**Linux 同语义开关在「灵犀输入法设置」语音页**
  ：写 input.conf「语音本地识别」+ 经官方脚本
  `lingxi-whisper-server` 启停；:9081 归设置界面，桌面「灵犀语音LLM」开关并存）。
  **模型路径两端同款优先级**（env `LINGXI_VOICE_ASR_MODEL`
  > `voice.json` 的 model > 默认 large-v3-turbo；win 侧 2026-12-21 起由
  ime_lingxi 现读 voice.json——**12-24 晚令起编辑器只读自检不写它**：
  语音页下拉与「选择即存→重启 whisper」撤除=切模型手改 voice.json，
  界面本地模型框按端口对号进程命令行自检显现役模型
  （默认关拍板，启停不入设置=2026-12-24 同 Linux），
  重启/换机后选择不回退；切模型保留 local_asr 现值）。
  总开关开 + exe+模型齐备才注入
  `LINGXI_VOICE_ASR_SERVER_URL`——缺一即 ≤60s 直接云端链（win 退化态）。
  挂了不自救：转写失败自动落云端链（与 Linux 停服语义一致），下次登录/IME
  重启恢复。进程内防双拉（Lock+30s 在途节流）同日落地——仅靠 health 幂等
  曾双实例同占 :9081（模型白载两份）。
- **实测**：`using Vulkan0 backend`（fp16+matrix cores）；13.1s 音频转写
  1239ms。云端链=`cloud-asr.conf`（模型 mimo-v2.5-asr，chat/completions
  +input_audio 官方同款协议）。

## 3. 配置（环境变量，server 侧）

| 变量 | 默认 | 说明 |
|---|---|---|
| `LINGXI_VOICE_DISABLED` | 未设 | `=1` 整体关闭语音（纯拼音行为不变） |
| `LINGXI_VOICE_ASR_MODEL` | `voice.json` 的 `model` | whisper-server 加载的模型路径（启动器读取：env > `voice.json` > 默认 large-v3-turbo；win 同款优先级；编辑器 UI 切模型入口已随 12-24 晚令撤除=界面只读自检、手改 voice.json） |
| `LINGXI_VOICE_ASR_TIMEOUT_MS` | `25000` | 单次 ASR 超时；input.conf「语音本地超时毫秒」（12-24，>0 时）优先于本值，只管本地转写臂，0=落本档 |
| `LINGXI_VOICE_RECORD_DEVICE` | 默认输入设备 | `parec -d` / `arecord -D` 的设备名 |
| `LINGXI_VOICE_MAX_MS` | `180000` | 最长录音，到时自动结束（封顶 230s：云端 ASR 唯一硬限 Base64≤10MB，16k mono WAV ≈234s 触顶）；**录音超 60s 最终转写直接走云端**（配 60s 超时下限），60s 以内先打本地 whisper（本地识别默认关，未开启=直接云端） |
| `LINGXI_VOICE_MIN_MS` | `300` | 低于此长度判“录音太短” |
| `LINGXI_VOICE_SILENCE_STOP_MS` | 未设（走 input.conf，缺省 **2000**） | A24 静音自动停：说话之后的连续静音达此时长自动结束录音进入识别；**没开口永不计时**（触发后先想再说不误停）。**档位优先级=本 env 显式设置 > input.conf「语音静音停毫秒」> 2000**（2026-12-22 两端对齐，win 拉起注入 2000 不受影响；0=关） |
| `LINGXI_VOICE_SILENCE_RMS` | `0.012` | 静音自动停的 0..1 归一 PCM RMS 判定阈值（16-bit PCM 按 `rms / 32768.0` 归一） |
| `LINGXI_VOICE_LLM_URL` | `LINGXI_LLM_URL` / `http://127.0.0.1:8080` | 整理用的 LLM 端点（代码默认 8080，environment.d 亦指 4B @8080）；可独立指云端 OpenAI 兼容 API（`https://` 完整端点地址，路径写法见 USAGE §4）——**语音整理走云端推荐形态**（12s 预算对云端延迟无压力） |
| `LINGXI_VOICE_LLM_API_KEY` | `LINGXI_LLM_API_KEY` | 整理端点鉴权 key；非空即带 `Authorization: Bearer` 头并走系统 curl 传输，云端失败静默回退 ASR 原文 |
| `LINGXI_VOICE_LLM_MODEL` | `LINGXI_LLM_MODEL` | 整理请求体 `model` 字段；**云端 API 必填**（如 `mimo-v2.6-flash` / `deepseek-flash`），未配置不带该键 |
| `LINGXI_VOICE_LLM_CHAIN` | `~/.config/lingxi/cloud-llm.conf` | 云端**兜底链文件**：按节列平台（名称/地址/模型/key/超时），整理与 F9 改写按序兜底；文件有效时取代 `LINGXI_VOICE_LLM_URL`。每次调用前现读，改文件保存即生效。**现役=纯云端两级**（MiMo `mimo-v2.6-flash` → DeepSeek `deepseek-flash`，超时各 10s；12-21 主人拍板 6s→10s、撤本地 1.7B 整理退路——实测整理质量不合格，两云同时失效基本只剩断网，**断网时无需整理**、失败自动上屏 ASR 原文；本地整理默认关闭，其他电脑需要时链尾自行加回本地节）。任务栏中/英图标右键菜单 →「配置」可直接编辑（唯一常驻入口，见 USAGE §4） |
| `LINGXI_VOICE_LLM_TIMEOUT_MS` | `12000` | 整理超时；失败回退 ASR 原文 |
| `LINGXI_VOICE_LLM_DISABLED` | 未设 | `=1` 只用 ASR，不做 LLM 整理（调试/降级） |
| `LINGXI_VOICE_PARTIAL_MS` | `2200` | 录音中流式转写间隔（毫秒）；`0` 关闭实时转写，只留波形/状态。累积超 30s 后暂停流式等最终结果 |
| `LINGXI_VOICE_KEEP_WAV` | 未设 | `=1` 才把 WAV 落 %TEMP%（排障；2026-12-21 起 WAV 全程内存直传，缺省不落盘） |
| `LINGXI_VOICE_DIR` | 未设 | 覆盖语音数据根目录（默认 `~/.local/share/lingxi/voice`——whisper 安装与 ggml 模型都在其下，install-voice.sh 同步认它）；换机/多套模型并存测试用 |
| `LINGXI_VOICE_ASR_SERVER_URL` | 未设 | P4 常驻 ASR：whisper-server 基址（`http://127.0.0.1:9081`）；**input.conf「语音本地端点」（12-24 端点字段化）优先于本值**，且转写臂每轮现读=改 conf 保存即生效不须重启（设置界面「语音」页「地址（含端口）」写入；win 同款=配置编辑器「语音」页「地址（含端口）」，同一把 conf 钥匙 2026-12-24 对齐）。配置后转写走服务（实测 0.13s vs CLI 0.82s），服务挂掉转写落云端识别链（2026-11-15 CLI 兜底退役）。启动：桌面「灵犀语音LLM」或 `scripts/start-whisper-server.sh`；win 侧由 ime_lingxi 按 `voice.json` 的 `local_asr` 开关注入（2026-12-22 拍板默认关=不注入、云端直走；env 显式设置视为手动开启、尊重不覆盖） |
| `LINGXI_VOICE_ASR_CLOUD` | `~/.config/lingxi/cloud-asr.conf` | 云端**语音识别兜底链**（同款节格式；两端均为「灵犀输入法设置/配置」按清单 `cloud-models.conf` 勾选排序生成的服务链，勿手改生成物，会被设置按清单重写）：本地 whisper server 失败（或未配置本地服务）后按序上云（MiMo `mimo-v2.5-asr` 等 OpenAI `input_audio` 形态，实测可用）；未配置本地服务但有此链时语音仍可用（启用门放宽，直接走云）。**录音超 60s 最终转写直接走本链**（跳过本地，60s 超时下限）。只进最终转写，不进流式增量（防云端调用费） |
| `LINGXI_VOICE_DICT_PUNCT` | 开 | `=0` 关闭口述标点映射（"逗号/句号/问号/换行"等 → 符号，规则层不过 LLM） |
| `LINGXI_VOICE_PY_GUIDE` | 关 | `=1` 整理 prompt 附转写逐字读音——S2 拼音引导 **4B 实测否决**（同音 0/4 且整理变保守，读音与错字自洽零信息量），存档复现用；正解 = whisper n-best 另排期（history/AI-S2-PYGUIDE.md（git 历史）） |
| `LINGXI_VOICE_POST_FIX` | 关 | `=1` 开启上屏前**先检后纠**门（N3）：词面覆盖率检（可疑段落）→ LLM 同音纠错 → 接受条件全过才用（长度比/改动数/覆盖率严格提升），任一不过**保留原文**；干净语料误纠=0 已 bench 验收（history/AI-N3-POSTFIX.md（git 历史）） |

`LINGXI_VOICE_RECORD_CMD` 是测试注入：用 `sh -c` 执行自定义录音命令，
stdout 必须是 16kHz/单声道/s16le raw。日常不需要设置。

`LINGXI_VOICE_PANEL` 是测试注入（A29，2026-12-23）：`"0"`/`"1"` 强制覆盖
poll 的 `panel` 面板在线标志（缺省按 voice_watch 订阅者推导）。E2E 确定性
用——真机上 GNOME 扩展是常驻订阅者，其断线重连退避会与 preedit 断言赛跑；
基线段注入 0（无扩展环境，preedit 兜底口径）、面板专项组注入 1（胶囊在
役，文本框零提示口径）。日常不需要设置。

`LINGXI_VOICE_EDITOR` 是测试注入：编辑窗助手程序路径（缺省按 PATH 查
`lingxi-voice-editor`，install.sh 装到 `~/.local/bin`；再退语音数据目录）。
找不到=识别完成回退直投。日常不需要设置。

**input.conf 键**（`~/.config/lingxi/input.conf`，server 热重载，见 USAGE §7b）：
「语音静音停毫秒」（缺省 2000，0=关）、「语音编辑窗」（**2026-12-24 起缺省
0=直投**，1=弹编辑窗确认制；server 启动期定性，改后 `pkill -x lingxi-server`
生效；win 前端每语音会话现读同键、即时生效）、「语音本地识别」（缺省
开，0=转写跳过本地 whisper 直走云端链，不用停 whisper-server 进程）、
「语音双击毫秒」（缺省 500，0=禁开录；**addon 启动读一次，重启 fcitx5 生效**）。

本机默认输入设备是 USB Newmine 时曾出现录到全零（硬件静音）；语音会明确报
“麦克风没有采集到声音”。可先查设备，再指定：

```bash
pactl list short sources
LINGXI_VOICE_RECORD_DEVICE=alsa_input.pci-0000_00_1f.3.analog-stereo \
  ~/.local/bin/lingxi-server
```

设置后需让 addon 重连（kill server 或重启 fcitx5）。若希望 addon 自动拉起的
server 也继承，把变量写进 `~/.config/environment.d/90-input-method.conf`
（登录期生效，需注销重登）或直接把 PipeWire 默认输入源设对。

## 4. 数据流与代码

```text
左 Ctrl 双击 / 触发键
  → addon: voice_start（短 IPC）→ server 启动 parec/arecord（setsid 独立进程组）
  → 录音期间 reader 线程逐块(~64ms)：
      算 RMS 电平 → 广播 {"type":"level"}；每 ≥PARTIAL_MS 对累积 PCM 快照跑一次
      whisper-server → 清洗 → {"type":"partial"}（流式转写）
  → 悬浮面板（voice_watch 长连接）收到 level/partial → 波形跳动 + 打字机文字
  → 单击左 Ctrl / 触发键
  → addon: voice_stop（短 IPC）→ server 结束录音、写临时 WAV、起识别线程
  → whisper-server（:9081 唯一本地层）→ 清洗文本（去空白/标记/中文间空格，静音幻觉过滤）
    （服务挂掉/未配置 → 云端识别兜底链，2026-11-15 CLI 兜底退役）
  → llama-server /v1/chat/completions（本机已有，普通 HTTP，不动进程）
  → **缺省直投（2026-12-24 主人拍板两端缺省反转；conf 显式「语音编辑窗 = 1」
    才走下方确认制分支）**：广播 {"type":"final"} → addon poll 交付
    commitString 上屏（Linux 直投切窗即取消=旧防错窗守卫；语音文本不落盘：
    审计/记忆均跳过）→ {"type":"idle"} → 面板淡出
  → 【确认制分支，「语音编辑窗」=1 时】server 转
    Confirming、拉起 lingxi-voice-editor（stdin 传文本），广播
    {"type":"phase","phase":"confirming","target":焦点程序名}（面板收起）；
    助手 Enter → {"op":"voice_confirm"} → Ready → addon poll 交付 commitString
    到确认时刻前台（目标 IC 选取排除编辑窗自身，见 §1 上屏行）；Esc →
    voice_cancel → Idle；助手异常退出 → Error「编辑窗
    已关闭，未上屏」；Ready 无人取件（addon 轮询链断）8s 限期归 Idle，
    文本就地丢弃不落盘（2026-12-23 楔死自愈）。关闭/降级路径 = 广播
    {"type":"final"} 直投（原链路）
```

`voice_watch` 事件流（一行一个 JSON，长连接、30s 心跳、断线由订阅方重连）：
`{"type":"phase","phase":"recording|processing","partial":"…","max_ms":180000}`（注册时补发当前状态快照；recording 事件带 `max_ms`=LINGXI_VOICE_MAX_MS，preedit/胶囊据此显示「已讲/上限」时长徽标；改写会话另有 `"mode":"edit"`）、
`{"type":"level","rms":…}`、`{"type":"partial","text":"…"}`、
`{"type":"final","text":"…","raw":"…","llm_used":…}`、
`{"type":"error","error":"…"}`、`{"type":"idle"}`、`{"type":"ping"}`。

`voice_poll` 响应同样带 `elapsed_ms`（已讲）、`max_ms`（上限）、`level`
（录音块 RMS 0..1 归一，win 浮标音量条消费，A27）与 `panel`（A29 面板在线
标志=voice_watch 订阅者非空；addon 据此把会话态 preedit 全让给胶囊，文本框
零提示）；面板缺席时 addon 在 recording 态整秒变化时刷新 preedit，拼出
「● 录音中… 0:12/1:00（…）」兜底。

| 文件 | 职责 |
|---|---|
| `server/src/voice.rs` | 录音进程/状态机/ASR/清洗/LLM 整理/静音检测/电平/流式转写/事件广播 |
| `server/src/protocol.rs` | `voice_start`/`voice_stop`/`voice_poll`/`voice_cancel`/`voice_watch` |
| `addon/lingxi-addon.cpp` | 左 Ctrl 双击 / VoiceHotkey 自定义热键、preedit 状态（含流式转写截断版）、轮询定时器、上屏/取消 |
| `addon/ipc_client.*`、`addon/lxjson.*` | 语音 IPC 客户端与 JSON 解析 |
| `patches/voicePanel.js` | 悬浮面板（波形/打字机/整理刷新）；由 apply 脚本装入扩展并挂载 |
| `scripts/install-voice.sh` | 用户级 ASR 运行时（CUDA 唯一形态）+ 模型安装/自检 |
| `~/models/Qwen3.6-35B-A3B.sh` | 35B Qwen3.6 开关 |
| `scripts/e2e_ibus_test.py` | 语音 E2E（假 ASR，验证左 Ctrl 双击 / VoiceHotkey→partial→watch→上屏→日志→取消） |

状态机：`Idle → Recording → Processing → Ready/Error →（poll 取走）Idle`。
`Ready/Error` 只交付一次；`cancel` 通过 generation 让在途结果失效。

## 5. LLM 整理规则

- 提示词要求：删口头语与语气词（嗯/呃/啊/那个/就是说/吧/啦/呀/嘛，无论句子长短一律删，问句「吗」保留）、补标点、用简体、纠正明显
  同音错字、保持原意、不扩写；V1.2 起（参考 Typeless）另加三条：
  1. **自我纠正只保留最终说法**（说了“不对，我是说明天”只留“明天”）；
  2. **口述步骤/列表结构化**为分行编号列表（换行原样上屏）；
  3. **中英混说保留英文原文**，不翻译。
- 输出校验：非空、中文输入必须有中文、长度在原文 1/4～2 倍+30 字内
  （下限从 1/3 放宽——自我纠正会自然删减；多行输出按去换行文本计长）、
  拒绝“抱歉/无法完成/作为 AI”等解释性输出。
- 任何失败（超时、连接失败、垃圾输出）**回退 ASR 原文**，不丢失用户说的话。
- 与逐键重排（A9）共用同一个 llama-server；语音请求超时更长（12s），
  不会修改/重启 llama-server。

## 6. 测试

```bash
cargo test                                   # 含 voice 单测（假录音/假 ASR/假 LLM/事件流/编辑改写/Confirming 状态机）
(cd addon/build && ctest --output-on-failure) # 含 voice JSON/IPC（partial/editor 字段、poll target 请求体）
python3 scripts/e2e_ibus_test.py --respawn   # 133 项（:8080 在线全量；2026-12-24 本地端点对齐轮实跑全绿，本轮 +4=本地端点组；旧速查 171/169 为多轮摘段〔A14/A19/A32〕后未复测的陈旧数，本轮校准），含左 Ctrl 双击 → 静音自动停 → 编辑窗确认制（stub 桩：改字确认/Esc 取消/崩溃报错/缺失直投）
                                             # 与 P4b 语音编辑组（替换/拒改红线/连续改写等 8 项）+ A29 面板在线组（LINGXI_VOICE_PANEL 注入：poll 带 panel=true/录音态 preedit 零提示；基线段注入 0=无扩展兜底口径）
                                             # 逐键 preedit 计时项贴线抖动=在案已知噪声
```

E2E 的语音段替换 `lingxi-server` 的 `LINGXI_VOICE_*` 环境，用假 ASR 和 1 秒
随机 PCM，不依赖麦克风/模型；结束时恢复默认 server。状态文件（学习/打点）
全程 /tmp 隔离，跑前无需备份（收尾按 environment.d 恢复生产环境）。

真实链路可以这样无回声验证（PipeWire null sink 的数字回环）：

```bash
pactl load-module module-null-sink sink_name=lingxi_voice_test
pkill -x lingxi-server
LINGXI_VOICE_RECORD_DEVICE=lingxi_voice_test.monitor ~/.local/bin/lingxi-server &
# 另开：双击左 Ctrl 后播放 /tmp/zh-wav/1.wav，再单击左 Ctrl，等上屏
```

## 7. 已知限制（v1.2）

- 半流式：面板文字约每 2.2s 成段刷新（非逐字流式）；CUDA large-v3-turbo
  实测 5s 语音从按结束到上屏约 1.5–3s（ASR ~0.8s + 整理 ~0.6s + 轮询开销）。
- 流式 partial 仍是一段一推理；单次转写已走常驻 whisper-server（:9081，
  0.13s），服务挂掉转写落云端识别链（CLI 兜底已退役，见 §1 常驻 ASR）。
- 流式转写与 llama-server 共享 GPU：语音期间重排会稍慢（in-flight 串行 +
  8s 短超时防抢占最终转写；`LINGXI_VOICE_PARTIAL_MS=0` 可关）。
- 累积超 30s 后暂停流式转写（全量推理变慢），只留波形等最终结果。
- CUDA 版首次安装需编译（约 3–8 分钟），依赖本机 CUDA toolkit；无 GPU/本地
  运行时不可用时转写自动走云端识别链（CPU whisper 已于 2026-11-22 移除）。
- 显存余量取决于 llama 模型：现役 4B + large-turbo 整卡 ~3.5GiB；换更大
  llama（35B 形态曾 ~13.4GiB）后 whisper 放不下显存，语音自动落云端识别链。
- 列表化整理输出含换行：多数编辑框正常，聊天框可能把 `\n` 当发送，实测为准。
- 默认只输出一段纯文本（无分段编辑/候选确认）；识别错字可上屏后按 F9 用
  语音编辑改写，或手动改。
- 语音编辑（F9）改写对象是"上一段上屏全文"：Wayland 下无通用选区捕获 API，
  真"选中一段再改"语义留 v2（剪贴板桥/应用协作评估）；改写对象超 1000 字
  暂不支持。
- 默认输入设备若静音会明确报错；不会自动切换设备。
- 语音文本不进个人学习（没有拼音配对信号），也不落盘（2026-11-05 主人
  定案：审计日志/用户记忆全跳过，只过内存）；如需“说得越多越准”，需要
  另做语音 n-gram/领域词学习且须显式 opt-in 存储，不在 v1 范围。

## 8. 排障：悬浮面板

| 症状 | 原因 | 处理 |
|---|---|---|
| 按热键只有 preedit、无面板 | 扩展补丁未装/未重登 | `bash scripts/apply-kimpanel-patch.sh` 后**注销重登**（GNOME 50 会话内换不掉扩展 JS） |
| 面板出现但无波形/文字 | server 未开流式（`LINGXI_VOICE_PARTIAL_MS=0`）或麦克风静音 | 查环境变量；看 server 日志；`pactl list short sources` |
| 面板一直不消失 | 订阅流卡住 | 重启 fcitx5/lingxi-server 即恢复；面板自身有 30s 心跳兜底 |
| 点胶囊没反应 | 只在录音中（=停止并整理）与完成/失败提示期（=收起）响应点击 | 属预期；整理等待期想取消用 `Esc` 或热键 |
| 想关掉面板 | — | `--uninstall` 扩展补丁，或忽略（无语音时面板不出现） |
| 编辑窗不弹/报「编辑窗已关闭，未上屏」 | 助手崩溃/取焦失败 | 查 `~/.local/state/lingxi/voice-editor.log`（server 落的助手 stderr，含 `editor: shown` 面包屑；>1MiB 启动时自动截断）；A28 首版=gi 版本钉序 bug（Gdk 裸 import 撞 gir1.2-gtk-4.0）已修 |
| Enter 后文本不落目标窗 / 状态区卡「语」+ 打不了字 | 跨 IC reset 曾杀全局轮询链（2026-12-23 实机楔死根因：任何其他窗口的焦点事件 reset 都会 cancelVoicePoll——会话发起 IC 卡死 recording 吞键、server 无人取件独走 ready） | 已修（reset 全局链按会话归属门控 + keyEvent 断链看门狗 5s 按键即强制收场 + server Ready 无人取件 8s 限期归 idle）；取证查 `~/.local/state/lingxi/voice-addon.log`（addon 落的链路面包屑，>256KiB 自动截断） |
