# 灵犀拼音（lingxi）

自研的本地中文拼音输入法：fcitx5 前端 + Rust 引擎 + 本地/云端 AI。核心追求——
**词翻得到、字翻得全**（候选不修剪：词库命中的词全量保留排前面，单音节给全部单字，
如 `yi` 823 个、`fu` 484 个，翻页翻到底）、**越用越顺手**（选词秒级学习、重启不丢）、
**AI 增强**（本地大模型逐键静默重排；语音识别默认走云端链、本地 whisper
备而不用，语音改写走云端整理链）。
精确命中恒排最前：打 `shiji` 首选「实际」，要「时间」请打全 `shijian`。

- 运行环境：Ubuntu 26.04 / GNOME 50 / Wayland / fcitx5 5.1.19（开发机实机）
- 双端同款：Linux（fcitx5）/ Windows（PIME/TSF），架构与功能取舍见 docs/
- 文档全中文；历史规格与验收纪要在 git 历史

## 特性一览

**基本打字**

- 全拼输入、`v`=ü（`lv`→绿/率/铝、`nv`→女）、边打边出（`zhongg` 同时给「中」和「中国」）、
  拼音缩写（`sj` → 实践/时间…，排在全文候选后）
- 组合内改错：`←` `→` `Home` `End` 移光标，`Delete` 删光标后字符——打错中间的拼音不用一路退到底
- 撇号 `'` 强制分音节：`xi'an` → 西安
- 不抢的键：大写、数字起始、带 Ctrl/Alt/Super 的组合键直接给应用

**长词前缀联想**

打着打着，长词自己出来——已打的拼音是某个长词（或你学过的句子）的**前缀**时，
整个词直接进候选：`zuokantianwai` → **坐看天外云卷云舒**；`zhonghuarenmingongheg` →
中华人民共和国；词库里的成语俗语都参与。多打出的必须是完整音节才联想（末尾半个音节走
普通补全）；短输入不联想防长句霸屏。默认生效，无需任何开关。

**候选窗：翻页与选词**

每页 10 个候选（数字键 1–9、0 选第 1–10；小键盘同义）+ 可点击「▸ 下一页」行；
`PgUp/PgDn`、`↑/↓`、`-/=` 翻页；`Space` 上屏游标候选；`Enter` 原样上屏拼音；
`Esc` 取消组合；`←→ Home End` 组合内移光标不改候选。

**候选窗删词与置顶**（组合态直接对候选按键）

- `Shift`+数字：**删词**——把误学的错词从个人学习层删除，当场生效（词库词只读删不掉，弹桌面通知）
- `Ctrl`+数字：**置顶**——提到首位，立即生效且**重启后仍是首位**（写入个人词库持久化）
- 撤销置顶：删 `~/.local/share/lingxi/overrides.dict.yaml` 里对应行，重启即恢复

**中英混输**（默认开）

打纯英文串不用 Shift 切换：`hello` → hello / hellos（8.2 万英文词表按常用度补全）；
词表没有的原样上屏兜底；**有中文候选的串永不掺英文**，门控干净。
Shift 点按切换中/英态的老行为不变。

**V 模式**（默认开；`v` 开头，拼音无 v 声母，零冲突）

| 输入 | 候选 |
|---|---|
| `vrq` | 2026年12月9日 / 2026-12-09 / 2026/12/09 / 12月9日 / 二〇二六年十二月九日 |
| `vsj` | 12:13 / 12时13分 / 12:13:58 / 12点13分 |
| `vxq` | 星期三 / 周三 / 礼拜三 |
| `v1984` | 一千九百八十四 / 壹仟玖佰捌拾肆 / 壹仟玖佰捌拾肆元整 |
| `v3+4*2` | 11 / 十一（先乘除后加减，支持括号与小数） |
| `v3.14` | 三点一四 |

日期时间取本机时钟实时生成；V 态里数字键是继续输入（算式连敲）不选词，选其他格式
翻页后 `Space` 或鼠标点；日期/计算结果不进学习，不污染词库；除零/残缺算式空候选原样上屏兜底。

**生僻词 / 人名：逐字确认**

词库里没有的人名（如「朱元璋」，词库里只有近音的「朱院长」）整串候选没有目标词——固定有一段「单字区」，逐字选完
自动学成整词：打 `zhuyuanzhang` → 翻页行提示「▸ 下一页·单字」→ 选「朱」（不结束组合，
输入框变成「朱yuanzhang」，自动停在下一音节单字区）→ 选「元」→ 选「璋」→ 上屏整词进学习，
下次首选直达。退格撤销最后一个已选字；`Esc` 整体取消；生僻字追加在整个列表末尾，
每个有字频的字都翻得到。

**本地逐键重排（AI）**

本机 LLM（llama-server :8080，Qwen3.5-4B）对 top-5 候选按上文+拼音重排，选中词提升
第 2 位——静默生效无任何标记打扰；第 1 位/空格/数字键永不参与，只改序不合成词条。
不在线时该键静默跳过，打字完全不受影响；重排结果可配云端链兜底。

**语音输入与语音改写**（Linux/Windows 两端同款）

- **双击左 Ctrl**（500ms 内两次干净点按，input.conf「语音双击毫秒」可调）开始录音；
  录音中**单击**左 Ctrl=结束并识别；识别/整理/确认中单击**不取消**（误碰不丢整段），
  取消走 `Esc`（确认中归编辑窗）。说完静音 2 秒自动进识别（「语音静音停毫秒」可调）。
  需要别的触发键可在 addon 配置 `VoiceHotkey` 自定义
  （如 `Alt+Space`，大小写不敏感；缺省空=不启用；win 侧仅双击左 Ctrl）
- `F9` **语音改写**：口述改法，AI 改写上一段上屏全文并原地替换（不支持原地改写的应用只通知不动原文）
- 识别默认走云端识别链（录音上限 180 秒）；本地 whisper（CUDA，约 1.5–3s）
  **备而不用**（2026-12-22 拍板，:9081 默认关闭、手动起服后才 ≤60s 先本地、
  失败落云端）；
  **语音文本不落盘**：不进学习、不做任何记录
- **上屏缺省直接上屏**（2026-12-24 拍板：编辑窗确认制转可选——调试期可
  查看/调整识别内容，功能成熟后日常直投；「语音编辑窗 = 1」或 win 配置
  编辑器「语音」页③ 开回弹可编辑窗：`Enter` 上屏到当前前台、`Esc` 取消）
- **深整**（自动档）：说正事（转写 ≥40 字）自动给正式书面版——去口头禅、口语转书面、
  长内容按语义分段、只改说法不删事实；随手短句保持自然语气，不公文腔
- 底部深灰胶囊随状态变形（录音=脉冲点+波形+计时 → 整理=转写预览 → 完成=✓），
  录音中点胶囊=停止并整理
- `Ctrl+C/V` 这类组合键不受影响：空闲时单击 Ctrl 照常放行，只有 500ms 内两次干净点按才触发语音

**个人选词学习**

选词即学几秒生效、重启持久、计数上限 30 次/词、30 天半衰期衰减、可一键清空。
文件 `~/.local/state/lingxi/learned.dict.yaml`；`lingxi-server learn-status` 查看、
`learn-clear` 一键清空。单条错词用 `Shift+数字` 删，不用清库。

**标点与中英切换**

中文标点/配对引号（`"` 第一次 `“` 第二次 `”`）/全半角（`Ctrl+.`）、多义标点面板
（`[` `{` `<` 弹 1–9 选）、组合态按标点=先上首选再上中文标点；Shift 点按切中/英
（切前把当前组合按首选上屏不留悬挂）；英文态所有键直接给应用。

## 使用速查

```text
1–9/0 选词        Space 上屏游标候选       Enter 原样上屏       Esc 取消组合
PgDn/↓/= 下一页   PgUp/↑/- 上一页         ←→ Home End 组合内移光标
Shift+数字 删词   Ctrl+数字 置顶          双击左Ctrl 语音      F9 语音改写
v 开头 V 模式     Ctrl+. 全/半角          Shift 点按 中/英
```

配置速查：

| 配置 | 路径 | 生效方式 |
|---|---|---|
| **图形设置界面「灵犀输入法设置」**（四页：输入/逐键重排/语音/模型配置） | 右键顶栏「中」菜单（左键单击图标=中英切换）/ 应用网格 / fcitx5 配置工具「灵犀」页 | 改动即存、保存即生效 |
| 输入方案（全拼/小鹤/自然码/微软）/模糊音/语音整理深度/语音本地端点/语音本地超时毫秒 | `~/.config/lingxi/input.conf` | 热重载，改完即生效 |
| fcitx5 addon（语音热键等） | `~/.config/fcitx5/conf/lingxi.conf` | `ReloadAddonConfig` 即时；重启 fcitx5 兜底 |
| 云端模型清单 `cloud-models.conf` + 服务链（整理 `cloud-llm.conf` + 识别 `cloud-asr.conf`） | `~/.config/lingxi/` | server 每次调用现读；清单=设置私有，两链=设置按勾选生成的产物（勿手改） |

模糊音可选组：zh-z ch-c sh-s n-l l-r f-h an-ang en-eng in-ing ian-iang uan-uang（`all`=全开，缺省关）。

排障利器：

```bash
lingxi-server diagnose <拼音> [候选数]   # 离线看每条候选的层/分数/切分构成
lingxi-server --check                    # 部署体检（词典+用例）
lingxi-server --version                  # 部署版本
lingxi-server learn-status               # 学了哪些词；learn-clear 一键清空
```

## 快速开始

依赖、词典安装和 fcitx5 配置见 [docs/INSTALL.md](docs/INSTALL.md)。最短路径：

```bash
cd ~/lingxi
export PATH="$HOME/.cargo/bin:$PATH"
bash scripts/install.sh          # 构建 Rust + addon，安装到 ~/.local，修环境/扩展并重启 fcitx5

# 可选：本地语音输入运行时（CUDA 版，需本机 CUDA toolkit；不 sudo）
bash scripts/install-voice.sh --cuda
# 无 GPU/不想编译时可不装：语音转写自动走云端识别链（cloud-asr.conf）
```

**系统词库**：单独仓库 [lingxi-dicts](https://github.com/Devin-Linux/lingxi-dicts)
（core/community 两文件 + 英文词表），解压到 `~/.local/share/lingxi/cn_dicts/`
（或用 `LINGXI_DICT_DIR` 指定目录）即可，详见 INSTALL.md §2。

安装脚本会改 `~/.config/environment.d` 与 kimpanel 扩展 metadata，
**需要注销重登一次**才完整生效（GNOME 50 的扩展/环境缓存限制，不是重启）。

**本机大模型**（逐键重排与语音整理/转写）@ **:8080**：在线=重排生效、语音链本地节
在场；不在线=重排静默跳过，语音整理/转写自动走云端兜底链（`cloud-llm.conf` /
`cloud-asr.conf`）。灵犀**已无桌面快捷方式**（2026-12-24 主人拍板撤除，入口收敛
顶栏/应用网格/fcitx5 配置工具三处）；本地模型启停走机外「模型控制台」
（桌面图标主人自管，四端口六选一：8080 大模型 / 8081 向量 / 8082 OCR /
9081 whisper，脚本 `~/models/model-console.sh menu`）。

重登后验证：

```bash
lingxi-server --check             # 三段自检：词典/学习文件/在线探针
lingxi-server diagnose lingxi     # 全新词库期望：1.灵犀 2.领先 3.领袖
```

日常输入：打 `lingxi` 应首选「灵犀」；`0` 选第 10 个候选；双击左 Ctrl 语音输入；
对上屏结果不满意按 **F9** 说出改法。本地大模型不在线也不影响打字。

## 常见问题

| 现象 | 处理 |
|---|---|
| 打拼音没候选/字母直接上屏 | 确认当前是灵犀（`Ctrl+Space` 切换）；还不行就重登 |
| 只有 0–1 个候选 | server 旧二进制/词典问题——重跑 `scripts/install.sh`，或 `lingxi-server --check` 定位 |
| 学过的词不生效 | `learn-status` 看是否真学上；被干扰词压住就 `Ctrl+数字` 置顶 |
| 删词弹「词库词删不掉」通知 | 正常——词库只读，学习词才可删；词库干扰词用置顶压住 |
| 置顶后想恢复原排序 | 删 `~/.local/share/lingxi/overrides.dict.yaml` 里对应行，重启 |
| 英文串想上屏原文却出了补全 | 直接 `Enter` 原样上屏；或补全里选原文候选 |
| V 模式打数字变成了选词 | 只有 `v` 开头才进 V 态；V 态数字=继续输入是设计，选其他格式翻页+Space |
| 默认重启后变回拼音/键盘 | fcitx5 写回问题，按 INSTALL.md §5 三步修复（Exit→改 profile→拉起） |
| 语音没反应 | `bash scripts/install-voice.sh --check`；确认当前是灵犀态；看「灵犀语音LLM」服务 |
| 语音提示「没有采集到声音」 | 麦克风静音/选错设备：`pactl list short sources` 查后设 `LINGXI_VOICE_RECORD_DEVICE` |
| F9 提示没有可改写文本 | 该输入框还没有上屏内容；或应用不支持原地改写（换个编辑器） |

## 文档

| 文档 | 用途 |
|---|---|
| [docs/USAGE.md](docs/USAGE.md) | 使用手册（开发口径）：按键、候选/翻页、AI、学习、配置、常见问题 |
| [docs/INSTALL.md](docs/INSTALL.md) | 依赖、词典、安装/升级/卸载、fcitx5/kimpanel/环境配置 |
| [docs/VOICE.md](docs/VOICE.md) | 语音输入：安装、热键、常驻 ASR、口述标点、配置、排障 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 组件、数据流、IPC、候选/AI/语音、数据路径、不变量 |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | 构建/测试/部署、加功能 checklist、排障手册、已知坑 |
| [docs/FEATURES.md](docs/FEATURES.md) | 功能状态总表：已实现/未实施/搁置否决/待规划（Linux↔Win 对照） |
| [docs/AI_PLAN.md](docs/AI_PLAN.md) | AI 增强方案：模型选型定案、里程碑与验收、回滚开关 |
| [docs/AI_PLAN-WIN.md](docs/AI_PLAN-WIN.md) | Windows 移植方向稿：W2 路线（TSF→PIME 定案）、阶段与验收 |
| [docs/AI_RESEARCH.md](docs/AI_RESEARCH.md) | 调研登记：行业趋势、学术清单、提案正文与参考文献 |
| [docs/WINDOWS.md](docs/WINDOWS.md) | Windows 端协作与移植指引（双机工作流、源码分治纪律） |
| [docs/ROADMAP.md](docs/ROADMAP.md) | 已完成里程碑、已知问题、后续功能建议 |

第一次改代码建议按 **ARCHITECTURE → DEVELOPMENT** 的顺序读；
只想知道怎么用看 **USAGE**；换机器/重装看 **INSTALL**。

## 仓库结构

```text
core/      Rust 引擎库（词典、音节、beam 搜索、学习覆盖层）
server/    lingxi-server：Unix socket JSON 服务、LLM 逐键重排、学习器、
           语音（whisper/LLM 整理/常驻 ASR）
addon/     fcitx5 C++ addon（InputMethodEngineV2）、lxjson、IPC client、tests
data/      overrides.dict.yaml（入库）；学习文件在 $XDG_STATE_HOME/lingxi/（不入库）
scripts/   install.sh、install-voice.sh、gpu-gate.sh、llama/whisper 服务脚本、
           双机同步、E2E、dict_tools（词库扩容+清洗）、bench、kimpanel 面板
patches/   kimpanel 语音悬浮面板；AI 行带补丁已退役（保留作历史档案）
win/       Windows 端源码（pime / llm-config / tsf 存档）
docs/      文档（入口 = docs/README.md 分层地图）
```

## 验证

```bash
export PATH="$HOME/.cargo/bin:$PATH"; cd ~/lingxi
cargo test                                   # 期望全 ok（合计 217）
(cd addon/build && ctest --output-on-failure) # 期望 2/2
python3 scripts/e2e_ibus_test.py             # 期望 133 项通过（2026-12-24 校准；153/171 为多轮摘段前旧数）
bash scripts/install-voice.sh --check        # 语音运行时/模型/设备自检（已安装时）
python3 scripts/e2e_c1_config_test.py        # C1 addon 配置化专项 7/7
```

注意：E2E 状态文件（学习/打点）全程 /tmp 隔离，跑前无需备份（见 DEVELOPMENT.md
「测试数据安全」）；收尾恢复生产 server 时按 environment.d 回填 `LINGXI_*` 全量即可。

## 环境红线（操作前必读）

- **不要 sudo**；不要动 `fcitx5-live` 单元。重启 fcitx5：普通代码/配置重载走 D-Bus
  `Restart` 即可；**改 `DefaultIM`/profile 必须走三步**（D-Bus `Exit` → 改
  `DefaultIM=lingxi` → `CurrentUI` 拉起）——`Restart` 退出时会把内存里激活的 IM
  写回 profile 覆盖默认输入法，见 [docs/INSTALL.md](docs/INSTALL.md) §5。
- 不要 kill 生产模型进程：llama-server（**:8080**）与 whisper-server（**:9081**）；
  降级测试用环境变量指死端口/假 LLM。
- 本机任何 llama-server 启动**必须钉主卡**：`CUDA_VISIBLE_DEVICES=0
  CUDA_DEVICE_ORDER=PCI_BUS_ID`（双卡拆层实测降速 20 倍）。
- 杀 `lingxi-server` 用 `pkill -x`（`-f` 会误杀自身 shell）。
- 改 server 后必须 release build + 安装再跑 E2E（E2E 测的是已安装副本）；
  改 addon 后必须重启 fcitx5；改 GNOME 扩展后通常需要注销重登。
- 完整清单与排障见 [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)、
  [docs/INSTALL.md](docs/INSTALL.md)。

## 赞助

灵犀拼音是业余时间打磨出来的项目，代码永远 GPL-3.0 开源，功能不受赞助影响。
如果它帮你翻到了想要的字、打字顺手了一点，可以请我喝杯咖啡 ☕：

| 微信 | 支付宝 |
|---|---|
| <img src="docs/sponsor/wechat.png" width="220" alt="微信收款码"> | <img src="docs/sponsor/alipay.png" width="220" alt="支付宝收款码"> |

每一份心意都是「越用越顺手」的燃料，谢谢 🦐

## 许可

本项目以 [GPL-3.0](LICENSE) 发布（Copyright © 2026 dw）。欢迎使用、修改与再分发；
分发衍生作品时请同样以 GPL-3.0 开源（自行使用、不发布则无任何义务）。

- 配套词库 [lingxi-dicts](https://github.com/Devin-Linux/lingxi-dicts) 同为 GPL-3.0
  （派生自 rime-ice 等上游，数据来源与许可声明见该仓 README）
- 构建与运行涉及的第三方项目（fcitx5、PIME、whisper.cpp、llama.cpp、Rust 依赖等）
  各按其自身许可，不因本许可改变
