# Windows 移植方向稿（AI_PLAN-WIN）

> 本文档定方向、定选型、定阶段；执行另开任务，按 §6 里程碑逐项实施。
> Linux 侧对等文档见 [AI_PLAN.md](AI_PLAN.md)；双机协作与工作流见 [WINDOWS.md](WINDOWS.md)；
> 现状架构见 [ARCHITECTURE.md](ARCHITECTURE.md)。
> 2026-11-03 由 Windows 侧 agent 起草；主人同日确认**双侧同一人**：里程碑
> 完成后推侧分支合并中心仓库，不单设跨机审稿环节，验收以 §6 里程碑表 +
> 主人实测为准。
> 2026-11-29 起按「规划+理由」原则精简：实施记录/验收数据移 git 历史
> （`git log -- docs/AI_PLAN-WIN.md`）。

## 1. 背景与已定结论

- Linux 侧功能里程碑 0–8 全部完成（[AI_PLAN.md](AI_PLAN.md) §5）；现役基线
  见 docs/README.md 快照（cargo 214 / E2E 153，2026-12-09）。
- **W1（server 跨平台）2026-11-03 完成**：named pipe（默认 `\\.\pipe\lingxi`）、
  数据目录 `%LOCALAPPDATA%\lingxi`、Linux 侧零行为变化（[WINDOWS.md](WINDOWS.md) §5）。
- **W2 选型历程**：2026-11-03 主人拍板 TSF 直写（完整论证见
  [WINDOWS.md](WINDOWS.md) §6.1——TSF 薄前端 + 全智 server 与灵犀架构同构、
  零第三方依赖）；**试错后 11-04 否决转 PIME 1.3 托管**（死因与定案见 §5）。
- 语音旁支定案：走 OpenTypeless 式「全局热键+录音+文本注入」，**不进 TSF**；
  11-22 曾拍板 win 不做语音（客户端面删），**12-08 主人亲自恢复（A24，触发键
  =双击左 Ctrl，两端同款（12-08 晚改键，右 Alt 同日作废）；详见 §6.5）**。
- W3 本地大模型：llama.cpp 官方预编译（Vulkan，核显）+ 官方 GGUF +
  `LINGXI_LLM_URL` 零代码接入（[WINDOWS.md](WINDOWS.md) §6.2）。

## 2. 架构映射（Linux → Windows）

同一套「薄前端 + 全智 server」，组件一一对应：

> 注：本表写于 TSF 直写选型期。W2 后转 **PIME 1.3 托管**（TSF 直写试错后放弃，
> `win/tsf/` 废弃存档，实际落点 `win/pime/`），路线不变。

| Linux | Windows（W2 起） | 说明 |
|---|---|---|
| fcitx5 进程 | 各应用进程内的 TSF Text Service（TIP DLL） | 薄前端，ctfmon 调度 |
| `addon/lingxi-addon.cpp` | PIME 引擎模块（Python，经 PIME 托管） | 状态机/键位/候选表逻辑照搬，宿主 API 换 PIME |
| kimpanel 扩展（候选窗/行带） | 自绘 Win32 悬浮窗 | AI 行带/语音胶囊是 W3+（行带已随 A14 撤除） |
| Unix socket（行分隔 JSON） | named pipe `\\.\pipe\lingxi`（W1 已通） | 协议逐字节同一套 |
| fcitx5 conf 配置 | 配置文件 | SocketPath/ServerCommand 等价物 |
| install.sh + environment.d + gpu-gate | 绿色部署包 v0.4.0（launcher-less）+ junction 免 UAC | 形态不同 |
| punctuation 模块（fcitx5-chinese-addons） | **前端自理**：自备中文标点映射 | TSF/PIME 无模块代劳；映射语义照搬 |

## 3. 不变量（全阶段适用，承 [ARCHITECTURE.md](ARCHITECTURE.md) §11）

1. **按键路径零等待**：每键 <10ms；同步 query、每键全量 buffer；LLM/磁盘/
   长锁不进按键路径。
2. **空格永远上词库首选**；数字键 1–9/0 只选词库候选。
3. **server 挂掉/连不上：静默降级**——preedit 照常、候选为空、空格原样上屏
   拼音，绝不崩宿主。后果分级：TIP 是宿主进程内 DLL，**崩溃连坐宿主应用**，
   比 fcitx5 addon 崩溃重一级——一切 COM/TSF 调用失败即降级，UI 与逻辑隔离，
   纯逻辑（lxjson/ipc）必须有单测钉住。
4. **协议未知键跳过纪律**（活契约）；需要新字段时两侧会审。
5. **零第三方依赖**：C++ 侧只用 Win32/TSF/CRT，不用 ATL。
6. **Ctrl/Alt/Super 组合键一律放行**，不抢系统/应用快捷键。
7. **Rust 侧（core/server）以 master 为权威**，win 侧重放项见 FEATURES §4。
8. **尽量用户级安装**；任何需要管理员的动作单独列出并经主人同意。
9. **随时可切回微软拼音**；卸载脚本必须干净（注册表 + 文件 + 启动项）。

## 4. 工具链与目录（W2-0 定案）

- **MinGW-w64 主线**（用户级装于 `D:\dev\tools\mingw64`，免管理员）；MSVC
  Build Tools 降为可选。**为什么**：MSVC 需管理员一次性装数 GB，MinGW 用户级
  即可编译 TIP；W2-0 冒烟零警告全绿实证可行。
- 单测形态：lxjson/ipc 测试做成本地测试 exe（ctest 驱动），对齐 Linux addon
  的 ctest 2/2。

## 5. W2 阶段定案与 PIME 转向（实施细节在 git 历史）

### TSF 直写（W2-0~W2-4 草案）→ 否决存档

- **有价值定案（若重启 TSF 直接复用）**：TIP 注册必须一次性管理员（TSF 两代
  注册 API 对用户进程一律 E_FAIL，HKCU 镜像不被枚举）；切换器可见还需
  `Category` 双向 11 分类 + HKCU 用户语言档案/SortOrder 两处；裸注册表写入
  后必须 nudge 触发事件，否则切换器列表不重建；MinGW 宽格式串必须 `%ls`、
  `IEnumXxx::Next` 尾批 S_FALSE 要接。
- **死因**：切换器能选中灵犀 profile，但 CTF **从不实例化**自研 DLL
  （DllMain 都不进，注册配方对照 Weasel 全对仍不加载）。代码存档 `win/tsf/`。

### PIME 前端托管（2026-11-04 定案，现役形态）

按约定转 [PIME](https://github.com/EasyIME/PIME) 1.3.0-stable：C++ 前端用
成品，lingxi 只做一个 Python 引擎模块经命名管道接 lingxi-server（协议与
Linux addon 逐字节同源）。**端到端已实证**。PIME 回包纪律（踩坑钉死）：

- **filterKeyDown/KeyUp 回包没有编辑会话**，里面做 showMessage 等编辑类操作
  = 宿主进程空指针退出；
- commitString 挂 keydown 回包时该键会泄漏给应用 → **commit 一律改 keyup 兑现**；
- 语言栏按钮无需会话（中/英模式图标走此路）；
- embedded py3.8 的 ctypes.wintypes 缺 WNDCLASSEXW/GUITHREADINFO 等
  （手写结构体在 ime_lingxi.py 头部）。

**部署配方（新机器复现用）**：
1. 装 [PIME 1.3.0-stable](https://github.com/EasyIME/PIME/releases)（安装器会
   捆绑自家引擎——装完立刻跑 `win/pime/uninstall-others.ps1`（管理员）：注销
   非 lingxi LanguageProfile + 删其它引擎目录 + 清 zh-Hant 关联）；
2. `win/pime/deploy-module.ps1`（管理员）把模块拷入 PIME 目录并 regsvr32 各
   架构 DLL（本机已换 junction 免 UAC 迭代，新机器用拷贝版）；
3. lingxi-server.exe + cn_dicts 放 `%LOCALAPPDATA%\lingxi\`；
4. 启动 pipe_server（自启为机外配置，随时会调整；手动 `restart-ime.ps1`）。
   移除输入法 = 反向 uninstall-others.ps1 + 卸载 PIME。绿色包
   make-green-package.ps1（0.4.0 起 launcher-less）。

### W3 两批（已随撤除收敛，仅存定案）

- **W3 第一批（记忆+整句）**：A/B 实证**记忆反馈增益真实**，但词库接管后
  同句去重吃掉整句是常态；整句/续写/记忆已随 master A13/A14 撤除
  （FEATURES §4），win 前端 AI 消费面同轮清理。
- **W3 第二批（语音）**：端到端实证可用（录音→whisper→整理→SendInput 注入）；
  **2026-11-22 主人拍板 win 不做语音**，客户端面全删（server voice.rs 留作
  Linux 现役共享源码；2026-12-08 主人亲自覆写恢复，见 §6.5 A24）。

## 6. 路线图：已实现与规划

### 6.1 已实现（一句话定案；版本/commit 与验收在 git 历史）

| 批次 | 内容与结果 |
|---|---|
| W1 | server 跨平台（管道门面/路径平台化），Linux 零行为变化 |
| W2 | TSF 直写否决 → PIME 托管端到端：暗色候选窗、中英 Shift、中文标点、CapsLock 直落、DPI 图标 |
| W2-3/4 | 键位对齐 §7.2 词库子集 + 绿色部署包（免安装器） |
| W3-1 | AI 增强端到端（记忆+整句+上文+槽位）——**已随 A13/A14 撤除** |
| W3-2 | 语音端到端——**2026-11-22 主人拍板 win 不做语音，已删**（2026-12-08 已随 A24 恢复） |
| W3-5 | AI 行带常驻+词库分页（dictLimit）——**已随 A14 撤除终结** |
| 基建 | 源码分治纪律；A9 重排（R10）/A12 逐字确认（R11）落地 |
| **A24** | **win 语音恢复 + 触发键两端改双击左 Ctrl（2026-12-08），当日实机验收通过**，见 §6.5 |

### 6.2 规划池（状态以 FEATURES 为准；正文依据见 AI_RESEARCH）

| 序 | 项 | 内容（含为何） | 状态 |
|---|---|---|---|
| R1 | U1 片段级重排 | lime dict-llm-v1 思想对齐 | ✅ 已落地 → ❌ 随 A13 撤除（失去对标基线，N7 需重议） |
| R2 | 标点多候选面板 | 对齐 Linux P3 能力（Win 无标点面板） | 提案，待主人点头 |
| R3 | 孤儿 server 治理 | PIMELauncher 重启留旧 env server | ✅ 随 PIMELauncher 退场落地（server-gen 代际）→ gen 机制随 A14 退役 |
| R4 | TTFC 冷启动优化（U3） | 参数/prompt cache 播种/预热；win 核显收益最大 | 提案 |
| R5 | 记忆触发器（U2） | 先判断本句要不要注入 few-shot | **门控注销（A14）**：记忆连根撤，重启需重建采集 |
| R6 | 语音拼音引导纠错（U4） | — | ❌ prompt 级 2026-11-05 实测否决（读音与错字自洽零信息量）；n-best 另排期 |
| A4 | 云端 LLM 多平台接入 | 端点即配置 + 多平台 failover（本地末位） | ✅ 已部署（A24 恢复后现役消费方 = 语音整理链 `cloud-llm.conf` + 云端识别链 `cloud-asr.conf`） |
| R7 | 容错解码 FK2C（U5） | 不假设拼音正确的序列→文字 | 远期（与候选质量冲突面先评估） |
| R8 | 万象词库 A/B（U6） | 替换/补充 rime-ice | 远期（对照对象=词库 v3） |
| R9 | 双拼/模糊音/撇号 | 三方案规则链机械推导 + 11 组模糊音 + 撇号墙 | ✅ 2026-11-07 win 全落地（Linux 待重放，FEATURES A8） |
| R10 | 本地逐键级 AI 通道 | NPU 证伪后拍板 vulkan 1.7B；候选重排 | ✅ 2026-11-22 落地（FEATURES A9）；assoc 联想同日撤除 |
| R11 | 逐字/分词确认 | 生僻词/人名单选单字、整词进学习 | ✅ 2026-11-26 落地（FEATURES A12） |

### 6.3 搁置区（重启需主人点头）

| 项 | 定案 | 重启条件 |
|---|---|---|
| F9 语音编辑（U7） | **主人 2026-11-04 搁置**：F9 功能键多应用冲突 | 热键改可配置后重议（技术核查结论存 git 历史） |

### 6.4 明确不做（除非主人点名）

- 安装器/自更新/签名（绿色包已覆盖自机部署）；
- 托盘（2026-12-21 试验轮整撤：语言栏右键菜单验收后双入口冗余，勿再提）/
  完整配置 UI（编辑器已做并迁 cloud-llm.conf 真链路=FEATURES A4；入口=任务栏
  右键「配置」唯一常驻）；
- TIP 多语言 / 候选窗主题定制；
- E2E 自动化（SendKeys 劫持前台焦点，与「实机即日用机」冲突）。

### 6.5 A24 语音恢复（2026-12-08，主人拍板）

**为何恢复**：win 语音 11-22 撤除的根因是「找不到不冲突热键」；本轮调研
（FEATURES 语音输入行 + WINDOWS §9）实证输入法根本不需要走全局热键那条
冲突最多的路——IME 内收键零冲突零钩子。主人对 macOS「双击 Fn」范式的
直觉正确，但 win 键盘 Fn 固件层吞键对 OS 完全不可见（本机 GetAsyncKeyState
全 VK 探针实锤），**双击修饰键正是 macOS 听写为无 Fn 场景的官方等价物**；
首拍双击右 Alt（0xA5 干净可见、AltGr 空置），**同日实机改键 双击左 Ctrl**
（主人：Alt 系高冲突易误触；VK_CONTROL 不分左右、本机仅左 Ctrl 键），
Linux 侧同步 Control_L（conf 键 VoiceCtrlDouble，随合并轮带上）。

**实现要点**：双击 Ctrl（两次干净点按 ≤0.5s 窗，conf「语音双击毫秒」可调）
→ voice_start；录音中单击=停/识别中单击=取消/Esc 取消；候选窗浮标（✓/✗
3s 自动收窗）；上屏走
SendInput 注入（PIME DLL 管道纯同步、异步 TSF commit 需 DLL 并发手术=超出
本轮风险预算；注入通道 11-04 首版本机实测可靠）+ **前台窗口守卫**（录音后
切窗放弃上屏）；server 新增静音自动停（`LINGXI_VOICE_SILENCE_STOP_MS` env
门控缺省关=Linux 零行为变化，开口后才计时）+ Linux 重写中丢失的 win 录音
两补丁（taskkill /T 树杀、cmd raw_arg）补回；录音器 lingxi-rec.exe 从
51e852a 复活；**本地 ASR=whisper.cpp Vulkan 核显版**（本机 MSVC+CMake+
LunarG SDK 构建 GGML_VULKAN=ON，whisper-server+large-v3-turbo-q5_0 574MB
部署 `%LOCALAPPDATA%\lingxi\voice\whisper\`，IME prewarm 线程 + HKCU Run
开机自启共用幂等函数拉起（**2026-12-22 主人第二拍板起默认关**：自启收进
`voice.json` `local_asr` 总开关，除非配置手动开启不自动启动；转写默认直走
云端链——云端识别质量够日用，本地备而不用），
exe+模型齐备才注入 LINGXI_VOICE_ASR_SERVER_URL——链序保持两端共同规则
不动：≤60s 先本地失败落云端链、>60s 直云端）；云端链模型=**mimo-v2.5-asr**
（官方 API 同款协议 chat/completions+input_audio，实测销案）。

**验收边界**：首版 cargo 189 / test_logic 语音 12 例 / 生产链冒烟已过；
同日同步轮收尾吸收 VAD 量纲归一修复并补齐左 Ctrl 三边界与 `_server_env`
合同，基线更新至 **cargo 190 / test_logic 语音 16 例**；
**当日主人实机验收通过（说话出字）**：13.1s 音频本地转写 1239ms（Radeon
860M Vulkan）、10.6s→984ms，两链（本地/云端）都在场。**踩坑存档**：
Win32 repeatCount 首按=1（重复≥2），长按过滤写 `!=0` 会把首按滤掉——
症状=双击键到达（fD 日志在）却永不触发；宿主对纯修饰键转发存在差异面
（Shift 可达/Ctrl 在部分窗口零转发，备胎=组合热键 Ctrl+Alt+V 与 Linux
同款，纯修饰键双击如遇新宿主失灵先怀疑转发差异）。

### 6.6 语音上屏改「编辑窗确认制」（2026-12-21，主人提案）

**为何改**：当日两起真实丢字事故暴露直注入链的两个根因——①86s 长口述
录音/整理期间前台窗口切走，旧「前台窗口守卫」把整理好的 260 字**整段
丢弃**（设计语义=「文本进错窗口比不上屏更糟」）；②重说的 33 字注入进了
不收键的窗口（配置编辑器的启动控制台），无声消失。两案的共同点是主人
对「字去哪了」零可见、零补救。主人提案：识别整理成功后不再直注入，先弹
**可编辑窗**，可顺手改字，按 Enter 才注入**当时**的前台窗口——确认权
交还主人，两个根因同时堵死。

**设计要点**：新 `_VoiceEditor` 窗类=全仓第一个**可聚焦**窗（现役胶囊/
候选窗刻意 NOACTIVATE，本窗有意打破——焦点是编辑的前提）；骨架照抄胶囊
（单例哨兵/WNDPROC 防回收/独立 UI 线程泵/PostMessage 跨线程/SetTimer
tid 规约），文本区=子 EDIT 控件系统原生接 IME（v1 用系统默认输入法改字，
不做 lingxi 自动激活），Enter/Esc 在子类化 wndproc 拦（32 位 python 用
SetWindowLongW/CallWindowProcW）。确认时序=Enter→先隐窗还焦点→等前台
归还→注入归还后的前台（页脚 300ms 实时显示目标窗标题，进错窗当场可见；
归还异常 AttachThreadInput 舞步拉回最后展示的目标窗）。**没有静默丢弃
路径**：注入失败 ✗ 提示+窗保留重试；Esc 才丢弃；不做超时自动丢弃。旧
「前台窗口守卫：窗口已切换，放弃上屏」随直注入退役（勿恢复）；conf
「语音编辑窗=0」退回直注入（降级路径保留：编辑窗初始化失败也直注入）。
编辑窗在屏时新语音触发互斥忽略（单例窗一份文本区，防覆盖未确认草稿）。
server/DLL 零改动。

**2026-12-24 缺省反转（主人拍板）**：功能成熟后编辑窗不再弹——**缺省
直投**（两端；server `input_conf` 缺省值同步翻转），确认制转可选（conf
显式 =1 或 win 配置编辑器「语音」页③ 开回；win 前端每语音会话现读、
即时生效）。**为何**：编辑窗本是调试期工具（识别内容过目/顺手改字），
云端识别+整理质量稳定后日常多一步确认反而碍事；后期如有需要再调出。
直注失败兜底弹窗带原文（无静默丢弃纪律保留）；直投固有取舍=录音/识别
期间切窗文本进切换后的前台窗（不丢字但可能进错窗），主人拍板接受。
编辑窗在屏互斥与开关值解耦（`peek` 只读探测防草稿覆盖）。同轮编辑窗
自适应重构（12-21 版折行量测 scale=2 二次缩放 + 210 死上限致长文本
裁字——高度改 EDIT 控件自报、上限=工作区高 70%、编辑中 EN_CHANGE
跟随）。

## 7. 范围外

- ~~语音任何部分（2026-11-22 主人拍板 win 不做）~~ → 2026-12-08 已随 A24 恢复（见 §6.5）；语音侧仅 F9 语音编辑继续搁置（§6.3）；
- 安装器正式化/自更新（见 §6.4；托盘 2026-12-21 已整撤，勿再提）；
- 标点多候选面板与「记住上次选择」（Linux 能力，win 取 R2 提案）。

## 8. 风险与回滚

| 风险 | 缓解 |
|---|---|
| TIP 崩溃连坐宿主应用 | 一切 COM/TSF 失败即降级（不变量 3）；纯逻辑单测钉住 |
| 宿主差异（UWP/elevated/终端/全屏游戏） | 宿主矩阵实测；不支持的场景明确「原样放行」降级 |
| named pipe 完整性级别（elevated 宿主） | 必要时 pipe 显式 SDDL 放宽 |
| 自绘窗被吞/失焦闪烁 | WS_EX_NOACTIVATE + toolwindow 样式 |
| 注册表/系统污染 | HKCU 优先 + 卸载脚本 + 随时可切回微软拼音（不变量 9） |
| SmartScreen/杀软误报未签名 DLL | 本地使用；签名需要时再议 |

## 9. 参考文献

- [TSF 官方文档](https://learn.microsoft.com/windows/win32/tsf/text-services-framework)
  ——键盘 TIP 生命周期、edit session、composition、UIElement
- [microsoft/Windows-classic-samples](https://github.com/microsoft/Windows-classic-samples)
  的 TSF 样例集——TIP 骨架/注册/键事件的官方参照
- [PIME](https://github.com/EasyIME/PIME)——开源 TSF 中文输入法框架，
  「TSF 薄前端 + 进程外引擎 + named pipe」与本方案架构同构
- Weasel 前端（WeaselTSF 源码）——仅前端形态参考；二开方案已排除
- OpenTypeless——语音旁路（全局热键+录音+文本注入）先例
