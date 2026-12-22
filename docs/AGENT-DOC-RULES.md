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
  发布已否决，勿重提**。
- GitHub 历史重置（2026-12-22 主人定案）：GitHub 只保留当前版本**单一提交**，
  不保留历史，后续发布更新自重置点重新积累。原因：25bcc2b 跨线首并把压平前
  旧线（388 提交，含开源清洁前个人信息）带上 GitHub。旧历史仅存本地
  history/* 留档（history/pre-github-reset-20261222 = 重置前全量可达点）；
  master/win-main 自此同线同根、普通合并，25bcc2b 的
  --allow-unrelated-histories 规程转历史参考；
- 改基线/口径的轮次须全库扫旧数字与旧措辞，固定三落点必查：
  **README 正文、INSTALL（含 §6/§8）、docs/README.md 快照**（历史上 A13/A14
  撤除轮都在这三处漏网）。

## 当前基线速查（2026-12-22）

cargo test 217（Linux，2026-12-22 合并轮实跑：core 81 + m1 1 + server lib 130 +
bin 4 + ipc 1；+3=win 12-21 语音修复轮新例幻觉覆盖率判定/配对引号/尾静音裁剪；
假录音家族竞态/env 竞态复跑即绿=已知噪声）/
win-gnu 205（2026-12-21 语音修复轮实跑：core 80 + M1 1 + server lib 119 +
bin 4 + ipc 1；+3=同上三例；前端 test_logic 303）/
ctest 2/2 /
E2E 159 项（2026-12-22 合并轮换版复跑 159/159 全绿，首跑 158+1=逐键 preedit
计时敏感项属已知噪声；历史构成：12-16 A18/A19 实机修键驱回归 +5=A18 真实键盘形态
exclam/'3'+Shift位/parenright 三形态自建自删词 + A19 联想窗 exclam 删自建对、
12-10 A25 备用触发键撤除改 VoiceHotkey +1、12-08 合并轮左 Ctrl 双击语音适配 +2；
C1 7/7）。
现役 LLM 触点 = A9 逐键重排 + A22 联想筛选（默认关）+ 两端语音（A24 后 win
恢复，触发=双击左 Ctrl + VoiceHotkey 自定义键（A25 缺省空），win 侧 12-08 实机验收通过、Linux 侧已合入部署并过 E2E）；
**整句/续写/用户记忆已撤除，勿恢复、勿重提**。

## 历史查法

`git log -- <文件>`；2026-11-29 文档收缩前的旧版全文：
`git show 67e49ae^:<文件>`。2026-12-22 GitHub 历史重置后，旧提交
（67e49ae / 25bcc2b / 重置前 master 等）仅存本地 history/* 留档分支。

## 动代码前另读

README「环境红线」（不 sudo、不 kill 生产模型进程、杀 server 用 `pkill -x`）、
[DEVELOPMENT.md](DEVELOPMENT.md) §3 各层改动清单。
