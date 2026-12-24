# 灵犀仓库文档工作守则（给 AI 协作者）

> **两端通用**（master / win-main 的 agent 都适用），2026-11-29 入仓。
> 本文件已接入必读路径：docs/README.md 分层地图 + WINDOWS.md §4.3；
> 主人也会把本文复制给其他 AI 做交叉检验。

仓库：本地中文拼音输入法。Linux 主线 = master（fcitx5 + Rust server）；
Windows = win-main 分支（PIME 托管）。个人自用项目，两台机器经 git 协作。

## 核心原则（主人 2026-11-29 定案）

文档**只记录三类信息**，简明扼要：

1. **规划**——待做什么、排序、依赖/门控；
2. **当初为何如此规划**——选型理由、设计动机、拍板依据
   （如「主人实机判定鸡肋」「NPU 实验证伪」「2B 实测 16/100 判负」）；
3. **去除的功能 + 去除原因**——撤除/否决记录必须保留（防止将来重提），一条一行。

**不写**：实施流水账、逐轮过程记录、验收数字（E2E 计数等）。
这些一律进 **git 提交信息**——提交信息即变更日志（中文要点列表，含验证数据
与撤除原因）。

## 文档分工（检索线）

- `docs/FEATURES.md` = 功能状态**唯一权威**（已实现 / 未实施·搁置·否决 /
  待规划 / 吸收登记处，Linux↔Win 同表对照）——状态变化只改它；
- `docs/ROADMAP.md` §2/§3 = 已知问题与批次排序；
- `docs/AI_PLAN.md` / `AI_PLAN-WIN.md` = 规划正文 + 理由（实施记录已删）；
- `ARCHITECTURE / USAGE / INSTALL / VOICE / DEVELOPMENT / README` = 操作手册，
  **保持完整**，不要为省行数牺牲可操作性；
- `docs/AI_RESEARCH.md` = 调研正文，只放正文不记状态；
- `docs/CHANGELOG.md` **已退役为指针——不要再往里写条目**，变更记录 = git log；
- `docs/WINDOWS.md` §9 = 定案摘要（每条一行），不再是只追加日志。

## 写作纪律

- 新条目默认精简体：一行一条（做了什么 / 为何 / 关键纪律）；
- 带日期的历史条目不改写（当时实况）；现役状态只改权威表（FEATURES）；
- 撤除纪律「**勿合回**」：win-main→master 合并轮不得把已撤功能（整句/续写/
  用户记忆/assoc）的分支带回来；
- 发布流向（2026-12-22 主人定案，覆盖旧「remote 为空」口径）：**发布只走
  Linux 侧**——win 改完 push win-main 进本仓库（SSD 中心仓库），Linux 合并
  进 master、实跑复验后推 GitHub（origin=Devin-Linux/lingxi）；**win 侧直接
  发布已否决，勿重提**。push 约束按侧区分（2026-12-22 主人明示）：AGENTS.md
  「只 commit 不 push」**仅限 Linux master 侧**；win-main 侧每轮
  **commit + push，但 push 仅限家里局域网**（SSD 中心仓库只在家庭内网可达；
  不在家只 commit，回内网补 push——不 push 中心仓库收不到，吸收轮无从
  做起）。
- GitHub 历史重置（2026-12-22 主人定案）：GitHub 只保留当前版本**单一提交**，
  不保留历史，后续发布更新自重置点重新积累。原因：25bcc2b 跨线首并把压平前
  旧线（388 提交，含开源清洁前个人信息）带上 GitHub。旧历史仅存本地
  history/* 留档（history/pre-github-reset-20261222 = 重置前全量可达点）；
  master/win-main 自此同线同根、普通合并，25bcc2b 的
  --allow-unrelated-histories 规程转历史参考；
- 改基线/口径的轮次须全库扫旧数字与旧措辞，固定三落点必查：
  **README 正文、INSTALL（含 §6/§8）、docs/README.md 快照**（历史上 A13/A14
  撤除轮都在这三处漏网）。

## 当前基线速查（2026-12-24 语音页本地端点对齐轮+win 侧语音/配置 UI 群轮吸收：语音页本地模型组=状态+地址/模型/PID/超时，本地端点转写臂每轮现读；win-gnu 校准 200）

cargo test 217（Linux，2026-12-24 本地端点对齐轮实跑全绿：core 78 + m1 1 +
server lib 133 + bin 4 + ipc 1；本轮 +3=「语音本地超时毫秒」键解析〔input_conf〕/
端点取值 conf>快照纯函数 / 本地超时档掐慢 ASR〔voice〕。**225 为吸收轮旧数未
复测——A32 撤联想轮摘邻接对族 11 例〔protocol/learn/local_llm/engine〕后速查
未同步，本轮实测校准**；12-23 +1=poll 面板在线标志〔订阅者推导 +
LINGXI_VOICE_PANEL 注入覆盖〕；同日修复轮 +1=Ready 无人取件限期归 Idle；
22 日 A28 轮 +6=静音停/编辑窗/本地识别 conf 解析 + Confirming 状态机 4 例
+ voice_confirm/poll-target 协议解析
〔确认改字交付/空文本取消/崩溃报错/助手缺失直投〕；假录音家族竞态/env 竞态
复跑即绿=已知噪声）/
win-gnu 200（2026-12-24 合并本地端点对齐轮 win 侧实跑全绿：core 77 + M1 1 +
server lib 117 + bin 4 + ipc 1；208=直投缺省轮旧数，其中 A32 同族撤除
-11〔邻接对族〕+ master 7db8170 新增 +3〔「语音本地超时毫秒」键解析/端点
取值 conf>快照/本地超时掐慢 ASR〕=200，与 Linux 225→217 的 -8+3 分布同构，
**「待 win 侧核对」注记就此校准**；win/tsf/lxjson 旧版移植对新协议字段按
「未知键跳过」兼容，无需随动；前端 test_logic **334**〔314 +
本轮 +20=缺省直投全链路/直注失败编辑窗兜底/在屏互斥 peek 解耦/loader 合同；
undo 系 4 例既有失败 stash 对照在案，Linux 无
PIME 框架件不复跑，以 win 侧实跑落档〕）/
ctest 2/2（+lxjson editor/panel 字段解析与 poll target 请求体）/
E2E 133 项（Linux 侧，2026-12-24 本地端点对齐轮实跑全绿；本轮 +4=「语音本地
端点」三级现读〔conf 无键走 env/运行中改 conf 不重启即生效/清空回落 env〕+
「语音本地超时毫秒」压 env 档掐慢 ASR 走云端兜底〔假 ASR 加 delay 参数〕；
**171/169 为旧速查未复测数——A14/A19/A32 多轮摘段后现脚本实数 133，本轮
校准**；基线段显式「语音编辑窗 = 0」断言零扰动；12-23 A29 轮
+3=面板在线组〔LINGXI_VOICE_PANEL 注入/
录音态 preedit 零提示/收场归 idle〕；逐键 preedit
计时敏感项连跑贴线抖动〔<10ms/<15ms 两断言轮替〕=在案已知噪声；
C1 7/7；12-24 吸收轮曾见 server 换版重启后 addon 重连竞态成组挂 10 项
〔转写链不通/热身键直通 commit='a'/状态行字面量提交〕，同组内前挂后过、
复跑即绿=环境竞态非代码回归）。
设置界面单测 55（`settings/test_lxconf.py`，2026-12-24 语音页组头两钮轮实跑
全绿 +2〔链候选池 `chain_candidates` 角色过滤与身份排除 / 池保清单序〕；
前基线 53=语音页本地端点对齐轮实跑 +6〔asr_base_url 三级 / 进程 -m 现役模型
与 --port 对号 / whisper_status 监听接线 / PID 四态文案 / 模型文案优先级 /
超时键解析与读写回路〕；47=自动识别轮基线；
win SelfTest/AutoSaveTest 用例移植 + Linux 细化〔节名合并、本地兜底
占位 local、保存行身份保持/新增平台输入落盘/改名勾选保留回归〕；
`--dry-run` 无头自检进 install.sh 第 5 步）。
现役 LLM 触点 = A9 逐键重排 + 两端语音（A22 联想筛选已随 2026-12-24 撤除轮下线，勿合回）（A24 后 win
恢复，触发=双击左 Ctrl（「语音双击毫秒」两端可调）+ VoiceHotkey 自定义键
（A25 缺省空，仅 Linux）；**上屏两端缺省=直投**（2026-12-24 主人拍板：
编辑窗确认制转可选——调试期工具功能成熟后默认关，conf 显式「语音编辑窗
= 1」开回〔win 配置编辑器「语音」页③ 开关写同一把钥匙〕；Linux 助手
lingxi-voice-editor、win 前端 `_VoiceEditor` 各按旧路径服役）；
**静音自动停两端现役 2000ms**
（「语音静音停毫秒」）；识别/整理/确认中单击 Ctrl 不取消；
**整句/续写/用户记忆已撤除，勿恢复、勿重提**。

## 历史查法

`git log -- <文件>`；2026-11-29 文档收缩前的旧版全文：
`git show 67e49ae^:<文件>`。2026-12-22 GitHub 历史重置后，旧提交
（67e49ae / 25bcc2b / 重置前 master 等）仅存本地 history/* 留档分支。

## 动代码前另读

README「环境红线」（不 sudo、不 kill 生产模型进程、杀 server 用 `pkill -x`）、
[DEVELOPMENT.md](DEVELOPMENT.md) §3 各层改动清单。
