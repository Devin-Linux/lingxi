# 灵犀拼音文档索引

> **核心入口 = [FEATURES.md](FEATURES.md)**——功能状态唯一权威总表（主人四层
> 结构：已实现 / 未实施·搁置·否决 / 待规划 / 待吸收登记处，Linux↔Win 同表
> 对照）。想知道项目现在能干什么、还差什么，先看它。
> 历史规格/验收/调试记录（原 `docs/history/`）已于 2026-11-22 移除，
> `git log -- docs/history/` 在 git 历史里查。

## 分层地图

**核心（状态）**

| 文档 | 角色 |
|---|---|
| [FEATURES.md](FEATURES.md) | **功能状态总表（权威）**：§1 已实现 / §2 未实施·搁置·否决 / §3 待规划 / §4 待吸收登记处 |

**手册（怎么装 / 怎么用 / 怎么改）**

| 文档 | 读它来解决 |
|---|---|
| [../README.md](../README.md) | 项目是什么、特性、快速开始、红线 |
| [INSTALL.md](INSTALL.md) | 换机、重装、升级、卸载；fcitx5/kimpanel/会话环境；词库 v2 换装/回滚（§2.1）、v3 清洗/重放（§2.2） |
| [USAGE.md](USAGE.md) | 按键表、候选/翻页、语音、AI、学习、配置项；云端配置与平台规格速查（§4/§4.1） |
| [VOICE.md](VOICE.md) | 语音深潜：安装、热键、常驻 ASR、协议/数据流、测试、排障 |
| [ARCHITECTURE.md](ARCHITECTURE.md) | 代码分层、数据流、协议、不变量、数据路径 |
| [DEVELOPMENT.md](DEVELOPMENT.md) | 构建/测试/部署；加功能 checklist；排障手册；历史文档指针（§8） |

**协作与日志**

| 文档 | 角色 |
|---|---|
| [AGENT-DOC-RULES.md](AGENT-DOC-RULES.md) | **AI 协作守则**：文档哲学+写作纪律——任何 AI agent（两端/外部交叉检验）动文档前先读 |
| [WINDOWS.md](WINDOWS.md) | win 端协作与移植指引（双机工作流、agent 守则、§9 定案摘要） |
| [CHANGELOG.md](CHANGELOG.md) | **已退役**（2026-11-29）：变更记录以 git log 为准 |

**规划与调研（状态以 FEATURES 为准，这里放正文与依据）**

| 文档 | 角色 |
|---|---|
| [AI_PLAN.md](AI_PLAN.md) | AI 线方案：模型选型定案、里程碑 0–8 定义与验收、风险回滚、第一轮文献 |
| [AI_PLAN-WIN.md](AI_PLAN-WIN.md) | win 侧方向稿（win 维护）：PIME 路线、R 池、搁置区、范围外 |
| [AI_RESEARCH.md](AI_RESEARCH.md) | 调研登记（三轮合并，S/T 编号）：行业趋势、学术清单、U/N 提案正文、参考文献 |
| [ROADMAP.md](ROADMAP.md) | 已知问题/技术债（P0–P2）+ 共享线/技术债/自研线排序细节（§3） |

## 建议阅读路径

- **快速了解项目现状**：FEATURES §1–§3（能干什么/还差什么/不做什么）。
- **第一次接手**：`../README.md` → `ARCHITECTURE.md` → `DEVELOPMENT.md` →
  `INSTALL.md`（把环境跑起来）。
- **改引擎/候选排序**：`ARCHITECTURE.md` 的「引擎」「不变量」→ `DEVELOPMENT.md` 的测试矩阵
  （M1/M2 打分与性能细节在 git 历史的原 history/ 文档里）。
- **改 addon/键位/候选窗**：`ARCHITECTURE.md` 的「addon」（键位 §7.2 / preedit 与 UI §7.4）→
  `DEVELOPMENT.md` 的坑表（P3 分页/标点调试纪要在 git 历史里）。
- **改 AI/学习**：`ARCHITECTURE.md` 的「LLM 通道」「学习」→ `AI_PLAN.md` 的对应里程碑
  （M3/M4 决策点/偏离在 git 历史里）。
- **改语音**：`VOICE.md` → `ARCHITECTURE.md` 的「语音输入」→
  `server/src/voice.rs` 单测 + E2E 语音段。
- **重装/换机/重启后异常**：`INSTALL.md` 的「安装」「重启/重登后快速检查表」与
  `DEVELOPMENT.md` 的「症状 → 原因」表。

## 新增/修改功能时文档放哪

| 内容 | 放哪 | 规则 |
|---|---|---|
| **功能/提案状态变化** | `FEATURES.md` §1–§3 | 状态权威唯一在此；过程证据写进提交信息 |
| 当前架构、协议、模块职责、不变量 | `ARCHITECTURE.md` | 设计变了就同步改，保持"现在是什么" |
| 构建/测试/调试/踩坑/加功能步骤 | `DEVELOPMENT.md` | 新坑先写进"常见坑"，再修代码 |
| 安装、升级、环境变量、fcitx5/扩展配置 | `INSTALL.md` | 部署步骤以它为准 |
| 用户可见按键/行为/配置 | `USAGE.md` | 行为变了同步更新 |
| 待办、技术债、批次排序 | `ROADMAP.md` §2/§3（状态列仍以 FEATURES 为准） | 做完移除，状态记 FEATURES |
| 提案正文/调研依据 | `AI_PLAN.md` / `AI_PLAN-WIN.md` / `AI_RESEARCH.md` | 只放正文，不重复记状态 |
| 变更记录 | **git log**（提交信息即变更日志） | CHANGELOG.md 已退役为指针（2026-11-29） |
| 里程碑过程记录 | git 历史（原 `history/` 目录） | 2026-11-22 起不再入仓；重要取舍写进 ARCHITECTURE/提交信息 |

## 当前状态快照（2026-12-09 更新）

- M1–M4、P3、V1 语音（含长音频分流/语音编辑）、AI 里程碑 0–8（7 蒸馏待数据
  积累）、云端兜底链（cloud-llm/cloud-asr）、N1–N5、R9 撇号分音节+模糊音、
  A12 逐字/分词确认全部完成；AI 整句增强已撤除（2026-11-26，FEATURES §4 A13）；
  **⇥ 续写与用户记忆已撤除**（2026-11-28，FEATURES §4 A14，连带 N4 场景感知/
  dictLimit 出清）；旧调试 CLI 已退役（cli 包移除，2026-11-07）；2026-11-22
  批次：A9 逐键重排、词库 v2 换装、CPU whisper 移除、4B 端口统一 :8080；
  2026-12-04：候选不修剪 A15 + **词库 v3 清洗**（搜狗层整层撤除+人名/破句/标题
  规则，2,272,769→1,898,783 条，INSTALL §2.2）win 先行、同日合并轮 Linux 落地；
  2026-12-06/07：A17–A23 批次（长词前缀联想/删词置顶/句尾联想降噪与默认关/中英
  混输/V 模式/#24 乘号修复/语音深整）；2026-12-08：**A24 win 语音恢复 + 两端语音
  触发键改双击左 Ctrl**（含 server 静音自动停 VAD 量纲归一修复）；
  2026-12-09：源码复核修复轮（P0 模糊音定长缓冲越界 + 学习撇号墙 + 语音日志
  泄漏 + vmode 时区等，win 侧修复轮 4 提交，合并轮共吸收 7 提交）+ **学习键撇号拍板 A：两侧统一保撇号
  独立键**（`xi'an` 与 `xian` 不同键，Linux 合并轮吸收）+ win 在役 server 换版；
  同日 Linux 合并轮收尾：addon #25-28（MSG_NOSIGNAL/语音编辑 invalid 拒改/
  V 态边界四小项/lxjson 深度闸）+ E2E 学习列断言随新规范键口径适配；
  同日晚 win 同步轮：ff 吸收 win 修复轮（#31 定时器互踩 + #30①③④ engine
  三小项 + #29 PIME DLL 补丁源），两机同源 a29db22，core +3。
  2026-12-22：**A28 语音方案对齐轮（主人逐项拍板）**——停止/取消语义销案
  （识别/整理/确认中单击不取消）、静音自动停两端现役 2000（「语音静音停
  毫秒」）、录音态只留状态、**上屏=编辑窗确认制**（server Confirming + GTK3
  助手 lingxi-voice-editor，stdin 传文本；「语音编辑窗 = 0」直投）、双击窗
  「语音双击毫秒」两端可调、「语音本地识别」开关（详见 FEATURES A28）。
  2026-12-23：**A28 实机修复轮**——两轮实机失败根因收口：助手秒退（gi 版本
  钉序）→ 助手 stderr 落 voice-editor.log；跨 IC reset 杀轮询链楔死（上屏
  落空/吞键/卡「语」三症状同源）→ reset 会话归属门控 + keyEvent 断链看门狗
  + server Ready 无人取件 8s 限期 + voice-addon.log 取证（详见 FEATURES A28）。
  同日：**A29 语音状态 UI 对齐轮**——主人两条拍板：①胶囊形态对齐 win
  `_VoiceCapsule`（话筒钮+正在听…+波形+已讲计时/整理=纯文字卡折行 ≤3 行
  自适应/完成即收无 ✓/错误 ✗ 红卡 2s；撤 12-05 恒高单行拍板）；②文本框
  零提示（「直接语音胶囊就够了」）——server `panel` 标志（面板在线 =
  voice_watch 订阅者非空，start/stop/poll 均携带）使面板在线时会话态
  preedit 全让胶囊、缺席才 preedit 兜底（详见 FEATURES A29）。同日修复
  轮两连（宽度对齐 win，详见 VOICE §1.1）：主人对比图打回「后面空了很
  多」（估宽 ~405 恒压过自然宽，右侧空 ~100px）→ 撤估宽改自然宽又打回
  「宽度又太小」（本环境面板级测宽返回未套扩展 CSS 的默认节点宽，行内
  label 压扁成点）→ 终案=布局常量拼装 ~372px 与 CSS 同源对齐；字号/
  波形/间距同轮按 win 比例上调。修复轮 3（12-22 截图）：行内小字
  label（计时/Esc）FILL 拉伸致偏高 ~4px 改 y_align 居中 +「正在听…」
  撤加粗（主人「没必要加粗」）。同日拍板：本地 whisper ASR **备而不用**
  （云端识别质量够日用，9081 默认关闭、桌面开关随用随开，Linux 侧；
  整理链超时统一 10s〔本机 cloud-llm.conf 落实〕）。同日第二拍板
  「**除非配置手动开启，不要自动启动**」：win 侧 prewarm 顺带拉起与
  HKCU Run 开机自启一并收进 voice.json `local_asr` 总开关（缺=关，
  编辑器页2「本地识别」开关写它；关=不注入 ASR URL 转写直走云端，
  开=原自启行为恢复；README 正文 ≤60s 口径同步对齐）。
  2026-12-24：**直投缺省轮（主人拍板）**——①上屏缺省两端反转为直投（编辑窗
  确认制转可选：调试期工具，功能成熟后日常直投；conf 显式「语音编辑窗 = 1」
  开回，win 配置编辑器开关写同一把钥匙；server `input_conf` 缺省值与 win 前端
  现读缺省同步翻转，E2E 基线段显式 =0 断言零扰动）；②配置编辑器三页化（原
  「大模型」页按功能拆分：页1 逐键重排 / 页2 语音〔① 识别 ② 整理 ③ 上屏方式
  开关〕/ 页3 模型配置，页签引用全量改口径）；③win 编辑窗自适应重构（高度改
  EDIT 控件自报、上限=工作区高 70%、编辑中 EN_CHANGE 跟随——修 12-21 版
  scale=2 量测二次缩放 + 210 死上限致长文本裁字）；④win 胶囊 processing
  无转写独占态居中（14px 主文本色与「正在听…」同级）。
  同日：**「灵犀输入法设置」Linux 图形设置落地（主人令「参考 Windows 界面、
  按此系统 UI 设置」）**——`settings/` GTK4+libadwaita 随系统主题四页（输入
  〔Linux 独有：双拼/模糊音/联想/语音热键〕+逐键重排+语音+模型配置，后三页
  对位 win 三页编辑器条目）；改动即存保存即生效（不挂退出保存钩子=win
  AutoSaveTest 事故教训）；云端配置清单/使用分离移植（清单 cloud-models.conf
  server 不读、勾选序生成两链、首启迁移只写清单不动两链，节名合并+本地兜底
  占位 local 保留勾选〔:8080 忽略 model 字段实测探针〕）；:8080 只读+模型控制台
  跳转、:9081 开关转发官方脚本；入口=应用网格+fcitx5 配置工具 ExternalOption
  按钮（addon OpenSettings 选项）+桌面快捷方式换装（原「灵犀云端模型配置」
  .bak 留档）；C1 专项改备份→恢复主人 addon conf（界面落地后 conf 是主人会
  改的文件）；同日追加 kimpanel **指示器定制 v2 + 胶囊独占态居中**（主人两
  轮拍板：一代曾把左键=拉起设置，旋即改拍板「左键=中英切换」）——addon 注册
  「中/英切换」action（lingxi-toggle-cn-en，与 Shift 点按共用 toggleCnEn），
  indicator.js 停 ClickGesture 接 button-press：左键单击顶栏「中」经 kimpanel
  TriggerProperty 触发该 action，右键菜单含「灵犀输入法设置」「fcitx5 设置」
  「重载配置」与「中/英切换」属性项；胶囊整理态无字独占时收成单行「识别
  中…」居中（win 12-21 同款；同日 A34 复拍板改保持录音态宽零跳变、文字
  居中）；走 apply-kimpanel-patch.sh 幂等补丁（卸载按
  锚点外科还原；gjs 语法门+迁移/回环字节一致验证；改 JS 需注销重登，addon
  仅 fcitx5 重启）；详见 FEATURES §1/§4 A30 与 USAGE §7。同日追加**设置瘦身
  轮 A31**（主人逐条拍板）：逐键重排去控制台跳转+文案精简、语音页 whisper
  模型选择改「本地识别端点」字段（新 input.conf 键「语音本地端点」缺省
  :9081，conf>env）、模型配置页撤本地块仅留云端清单、**新增平台点击即落盘**
  修复（原只加行不保存，关闭即丢）、F9 语音改写缺省反转默认关；详见
  FEATURES §1/§4 A31。同日追加**句尾联想二撤轮 A32**（主人拍板「联想功能
  鸡肋不要」，首次 2026-11-22 撤 LLM 生成版，本次连数据驱动重建版+A22 筛选
  一并下线）：server op/learn 邻接对/conf 四键/addon 联想窗全链摘除（A17
  中途联想保留），设置页联想组退场，E2E A19 段摘除；撤除记录见 FEATURES
  §4 A32 与 §2.1 纪律表。同日追加**整理去重轮 A33**（主人实机拍板）：深整/
  轻整两路整理 prompt 增「同一意思前后重复（含换个说法的复述）合并为一次
  表述」规则，内容保真红线与 sanitize 下限守门不动。同日追加**语音页分组
  层级+胶囊零跳变/重连加速+平台复制修复轮 A34**（主人实机五拍板）：语音页
  「语音识别」组其下分「云端模型」「本地模型」两来源 ExpanderRow 子层级
  （默认展开）；四页页签补贴题图标（无图标时 libadwaita 渲染占位框）；胶囊
  识别中独占态宽度保持录音态（说完话零跳变、文字居中）；胶囊断线重连加速
  （退避 1s 起+socket 重建监视即连，server 换版重启不再掉 preedit 兜底）；
  **新增平台复制行根因修复**——Adw 组迭代只达内部 GtkBox，remove 一直
  no-op、旧行全量追加（新增/调序/删除三处同染），改行引用自持清理。
  同日追加**入口收敛轮 A35**（主人拍板）：设置界面**桌面快捷方式入口撤除**
  （「已无需设置，可以删除，另外两个入口保留」——顶栏右键菜单/应用网格/
  fcitx5 配置工具三处覆盖；install.sh 换装段改幂等清理段，既有
  lingxi-cloud-llm.desktop{,.bak} 删除、**从无新建逻辑，新机部署不会新建**；
  识别中居中四轮收敛同日落定：实机 allocation 日志定位双 padding 挂两层
  真凶，修复确认后诊断代码摘除）；文档六处桌面快捷方式旧口径同步
  （含 whisper/llama 启停「桌面快捷方式」旧提法改机外模型控制台）。同日追加
  **win 逐键重排页对齐轮**（主人令「参考 Linux 端的界面设置」+同日追加「模型
  按端口自动识别」「PID 段分辨 SSH/本地」）：编辑器页1 改 Linux 同款两卡——
  「状态」单行（:8080 运行态，5s 定时探测；启停不入设置=A31 同哲学）+
  「本地端点」地址/超时可编辑、模型/PID=只读自动识别（local-llm.conf 首节
  〔LINGXI_LOCAL_LLM_CHAIN 覆盖同 server〕；模型 conf 现值优先=手填仍生效、
  留空=请求体不带 model +灰字展示 /v1/models 现役名；PID=本机进程或端口
  监听者名〔如 ssh=隧道〕；600ms 去抖、超时 0=留空=服务端默认 250ms）；页1
  「开/关 本地进程」撤，页3「开/关」接回（实勘 WPF 重写以来两 llama 开关
  按钮均未挂接=Toggle-Llama 零调用点，一并修复）；SelfTest/ProbeDlg 同步扩。
  同日追加**win 模型配置页卡化轮**（主人令「取消本地模型，仅保留云端模型；
  界面按 Linux」）：页3 本地两族卡（llama/whisper 状态+开关+「浏览…」）整撤
  〔llama 拉起归 start-llama-server.cmd、whisper 模型选择收敛页2①、
  voice.json `local_asr` 标志归脚本/手改=A31 同款哲学，勿重提〕；云端网格
  改 **PlatformRow 同款平台卡列表**（折叠头 名称+「整理·识别」副题+卡头
  删除/测试/下移/上移/展开五钮；展开 8 字段=名称/地址/API KEY〔遮蔽+眼睛〕/
  整理模型/整理超时/识别模型/识别超时/扩展参数；500ms 去抖改动即存，数据层
  $Script:Rows+Save-All 全套语义零变化）；「云端模型」卡题随主人令改
  「模型配置」；SelfTest/AutoSaveTest/ProbeDlg 全绿（ProbeDlg +页3 卡化/
  本地撤除断言 +卡编辑回写核）。
- 测试基线：`cargo test` 225 全绿（core 81 + M1 集成 1 + server lib 138 + bin 4 +
  ipc 集成 1，2026-12-23 A29 轮实跑 +1=poll 面板在线标志；12-24 缺省翻转轮
  input_conf 断言反转不增减用例数，Linux 侧吸收轮复跑核数相符；22 日 A28 语音对齐轮
  +6=静音停/编辑窗/本地识别
  conf 解析 + Confirming 状态机 4 例 + voice_confirm/poll-target 协议解析）；
  win-gnu 208（core 80 + M1 1 + server lib 122 + bin 4 + ipc 1，2026-12-24
  直投缺省轮实跑全绿；server lib 口径 12-22 吸收轮 +3=A28/A29 win 可见新增
  〔Confirming/voice_confirm/静音停 conf 档位/poll panel 标志〕，lxjson 旧版移植按
  「未知键跳过」兼容）；`ctest` 2/2（+lxjson editor/panel 字段/poll target 请求体）；
  E2E 171 项（Linux 侧；基线段显式「语音编辑窗 = 0」断言零扰动）；
  win test_logic **334**（314 + 12-24 直投缺省轮 +20=直投全链路/失败兜底/
  互斥解耦/loader 合同；undo 系 4 例既有失败 stash 对照在案）；编辑器
  SelfTest/AutoSaveTest/ProbeDlg PASS（+input.conf 上屏开关读写回路
  +local-llm.conf 本地端点读写回路）。状态文件全程
  /tmp 隔离，**跑前无需备份**；E2E 收尾按 environment.d 恢复生产环境。
- 扩展/会话环境改动受 GNOME 登录期缓存限制：装完/改完需**注销重登**一次
  （不是重启 fcitx5），详见 [INSTALL.md](INSTALL.md)。
- 已知限制与优先级见 [ROADMAP.md](ROADMAP.md)。
