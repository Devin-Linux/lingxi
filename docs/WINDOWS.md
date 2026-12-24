# Windows 端协作与移植指引

> **给谁看**：在 Windows 电脑上查看/开发本仓库的人，以及在那台电脑上工作的 AI agent。
> **怎么用**：无论人还是 agent，从本文档冷启动即可接手；深入细节按 §1.3 的索引读其他文档。
> **维护**：状态变化时更新对应小节，重大变更记入 §9 定案摘要（每条一行，
> 过程细节归 git 历史）。
> 本文 2026-11-03 由 Linux 侧会话创建（commit 20badfc 之后）。

## 1. 项目一页纸

### 1.1 这是什么

**灵犀拼音（lingxi）**：Linux/GNOME 上的 fcitx5 输入法，特色是本地 LLM 增强——
拼音引擎（纯 Rust）+ fcitx5 addon（C++）+ lingxi-server（Rust，接本地 llama.cpp
做逐键重排；续写/记忆已于 2026-11-28 撤除，FEATURES §4 A14）+ 语音输入
（本地 whisper.cpp ASR + LLM 整理 + 口述标点 + F9 语音编辑）。本地运行为主，
云端大模型/云端识别兜底链可配
（现役配置口径见 [USAGE.md](USAGE.md) §4，2026-11-05 起）。

### 1.2 当前状态（2026-12-09 更新）

- 功能里程碑 **0–8 全部完成**（docs/AI_PLAN.md §5；7 蒸馏目标随整句/续写相继
  撤除需重议）
- 测试基线：`cargo test` **202 全绿**（win-gnu：core 80 + M1 集成 1 +
  server lib 116 + bin 4 + ipc 集成 1，2026-12-09 晚修复轮实跑（#31/#30①③④
  +3），全绿零警告；M1 自 v2 词典轮起首次实跑 16 用例；Linux **214** 为
  12-09 晚同步轮实跑（吸收 win 修复轮 core +3））；addon `ctest` 2/2；
  E2E **153/153** 全绿（12-08 合并轮左 Ctrl 双击适配 +2，12-09 收尾轮随规范键
  断言适配复跑，C1 7/7；逐键/查询延迟
  项轮次间漂移=已知噪声）；win 侧同源 server cargo test 全绿 +
  `test_logic` 离线仿真全绿（241 checks，含 12-09 复核轮 Ctrl+Shift 和弦/
  idle 收窗 5 例、同日晚 #31 tid 拆分回归 8 例）+ e2e 隔离联调双模式全绿 + 实机手测（win 侧口径见
  FEATURES §1）
- 最近一批：12-24 **win 模型配置页卡化（主人令「取消本地模型，仅保留云端模型；
  界面按 Linux」）**——页3 本地两族卡整撤（llama/whisper 启停与「浏览…」退出
  设置=Linux A31 同款；whisper 模型选择收敛语音页①）、云端网格改 Linux
  PlatformRow 同款平台卡列表（卡头 名称+整理·识别副题+删除/测试/下移/上移/
  展开五钮，展开 8 字段+KEY 遮蔽眼睛；数据层零变化）、卡题改「模型配置」
  （详见 §9 当日条目）；此前 12-24 **语音缺省直投拍板落地（两端）+ 编辑窗转可选 + 编辑器三页化
  + 编辑窗自适应重构 + 胶囊「识别中」居中**（详见 §9 当日条目）；此前 12-22
  **本地 ASR 默认关拍板落地（win 侧门控）**——prewarm 顺带
  拉起与 HKCU Run 开机自启收进 `voice.json` `local_asr` 总开关（缺=关，
  编辑器页3 开关写〔12-24 晚该开关随本地卡撤出设置，标志归脚本/手改〕；
  关=不注入 ASR URL 转写直走云端，开=原自启恢复），
  test_logic +11 例；此前 12-08 **A24 win 语音恢复 + 两端触发键改双击左 Ctrl**（本地
  whisper.cpp Vulkan 核显版 ~~常驻~~ `:9081`（12-22 起 local_asr 开关门控，默认不自启）+ 云端 `mimo-v2.5-asr` + server 静音自动停
  VAD `rms / 32768.0` 量纲归一修复 + 两端左 Ctrl 三边界对齐，实机验收通过）；
  此前 12-06/07 **A17–A23 批次**（长词前缀联想/候选窗删词置顶/句尾联想降噪与
  默认关/中英混输/V 模式与 #24 乘号修复/语音深整 + A15 真词命中不装配拼字组合）；
  此前 12-04 **A15 候选不修剪 + 词库 v3 清洗**（搜狗层整层撤除，1,898,783 条；
  词库实体迁 `D:\dev\lingxi-dicts` / `/mnt/SSD/lingxi-dicts`）；此前 11-26/28
  **A12 逐字确认 + A13 整句/A14 ⇥ 续写与用户记忆撤除**；此前 11-22 批次（A9 逐键
  重排、词库 v2 换装、CPU whisper 移除、4B 端口统一 :8080、合并模型改为定期
  `git merge win-main` 进 master，03e39ef 起；彼时撤除的 win 语音已由 12-08 A24
  覆写恢复）

### 1.3 文档索引（按需深入）

| 文档 | 内容 |
|---|---|
| [README.md](../README.md) | 项目概览、快速开始 |
| [AI_PLAN.md](AI_PLAN.md) | AI 方向稿：选型定案（4B-Q4）、里程碑 0–8 与验收 |
| [ROADMAP.md](ROADMAP.md) | 全部里程碑台账、测试基线、已知技术债 |
| [ARCHITECTURE.md](ARCHITECTURE.md) | 组件、数据流、IPC 协议、数据路径、不变量 |
| [DEVELOPMENT.md](DEVELOPMENT.md) | 构建/测试/部署、加功能 checklist、已知坑 |
| [VOICE.md](VOICE.md) | 语音输入全文档（热键/常驻 ASR/语音编辑） |

## 2. 仓库与运行时地图（Linux 主机视角）

理解"哪些是仓库、哪些不是"，是避免误操作的关键：

```
/mnt/SSD/lingxi            ← 仓库真身（ext4 NVMe，双机共享的实体）
/home/dw/lingxi            ← 软链 → /mnt/SSD/lingxi（Linux 侧一切文档/脚本按此路径书写）
    │  scripts/install.sh   ← 仓库 → 本体的发布桥
    ▼
~/.local/bin/lingxi-server  ← 输入法本体（运行用的安装副本）
fcitx5 插件目录 liblingxi.so ← addon 安装副本
~/.local/share/lingxi/      ← 词库(symlink→/mnt/SSD/lingxi-dicts,与源码同级) + 语音数据（不在仓库）
~/.config/fcitx5/、autostart/、environment.d ← 配置与自启（不在仓库）
~/models/                   ← llama.gguf / whisper 模型（GB 级，不在仓库）
```

**铁律**：改源码不会影响正在运行的输入法——必须跑 `scripts/install.sh`
重新发布（历史教训：E2E 测的是安装副本，旧二进制会假失败）。

## 3. Windows 端接入（人的操作）

### 3.1 一次性配置

```powershell
# 装 Git for Windows（git-scm.com）之后、clone 之前：
git config --global core.autocrlf false   # 禁换行符转换；仓库已有 .gitattributes 双保险（统一 LF）
```

### 3.2 工作流（2026-11-04 修订：源码分治 + 思想吸收，纪律细则见 §8）

```text
SSD 中心仓库（非 bare，Linux 侧工作区）
   │  git clone \\dw-PC\SSD\lingxi（一次性）
   ▼
Windows 工作副本（独立 clone，如 D:\dev\lingxi）
   │  改代码 → commit → push origin win-main
   ▼
Linux 侧吸收（只取思想层：docs/调研/规则 checkout 落 master；
   win 侧源码永不 merge 进 master，思想按 Linux 自身实现另落）
```

> ⚠️ **2026-11-22 口径更新**：上图与「win 侧源码永不 merge 进 master」规则已
> 作废——现为**定期 `git merge win-main` 吸收共享源码**（win/** 在 master 正常
> 跟踪，首例 03e39ef），现行纪律见 §8 顶部；下文保留为 11-04 版本记录。

- **为什么不再直推 master**：updateInstead 的"工作区必须干净"检查在**推送方
  （Windows）透过 SMB 执行**，Samba 权限位映射失真造出幻影 mode diff，检查
  永远失败——与 Linux 侧真实状态无关（2026-11-03 实测定案，详见 §9）。
  推侧分支只更新 refs、不碰工作区，所以总能成功。
- `win-main`（2026-11-04 自 `win-incoming` 改名——旧名是"待合并推侧分支"时期
  遗留，现为 **Windows 端持久主线分支**、不再是待合并队列，不删除）；两端功能
  差异清单见 [FEATURES.md](FEATURES.md)。
- win 侧获取 Linux 主线进展：`git fetch origin && git merge origin/master`
  （并入 win-main，方向与 §8 纪律不冲突——Linux 为主、win 吸收 Linux 源码
  是允许方向）。
- Samba 共享名 `[SSD]`（path=/mnt/SSD，force user=dw），主机名 `dw-PC`（内网 IP 不入仓）
  （2026-11-28 换网段，旧地址作废，见 §9 同日条目）；
  只浏览不开发的话，资源管理器直接打开 `\\dw-PC\SSD\lingxi` 即可。

### 3.3 复制即用：PowerShell 命令清单

**首次接入（一次性）**——打开 PowerShell 整段复制，目标路径按需改：

```powershell
# ① 基础配置（装好 Git for Windows 后执行；已配过就跳过对应行）
git config --global core.autocrlf false        # 禁 CRLF 转换（必须）
git config --global user.name  "dw"            # 同一人：姓名两台一致
git config --global user.email "dw@win.local"  # 邮箱带机器后缀区分电脑：
                                               #   Linux 侧 = dw@lingxi.local（既有）
                                               #   Windows 侧 = dw@win.local
                                               # git log 里看邮箱即知哪台机器提交

# ② 克隆仓库
git clone "\\dw-PC\SSD\lingxi" D:\dev\lingxi

# ③ 验证（应看到最新 commit 顶在 git log 首行、working tree clean）
cd D:\dev\lingxi
git log --oneline -3
git status

# ④ clone 后第一个动作：读 docs/WINDOWS.md（人看 §3/§4，agent 按 §4 守则开工）
```

**首次访问会弹 Windows 凭据窗口**：用户名 `dw`，密码 = 这台 Linux 机上设置的
Samba 密码；勾选"记住凭据"后续免输。

**日常同步（每次开工/收工）**：

```powershell
cd D:\dev\lingxi
git pull                      # 开工前：收 Linux 侧最新
# ……正常编辑、git add、git commit……
git push                      # 收工：推回 SSD 中心仓库
```

**备用方案**（UNC 直接 clone 报错时）：

```powershell
# 先映射盘符再 clone
net use Z: \\dw-PC\SSD /user:dw * /persistent:yes
git clone Z:\lingxi D:\dev\lingxi
```

### 3.4 卫生纪律（Windows 侧必守）

1. **构建范围**：Rust workspace（core/server）自 W1 起可在 Windows 构建/测试
   （`cargo test` / `cargo build --release`，见 §5；cli 包已于 2026-11-07 从
   workspace 退役，不再产出 `lingxi.exe`）；CMake/ctest/E2E 仍只能在
   Linux 侧跑（依赖 fcitx5/实机）
2. **编辑器保持 LF**（VS Code 右下角可看）；`.gitattributes` 已强制，但别在编辑器里反向覆盖
3. Windows 侧改过的 `.sh` 脚本回 Linux 可能丢执行位 → `chmod +x` 补一下
4. 构建产物（target/、addon/build）永远不提交（已 gitignore）
5. git 提交规范见 §4.2
6. **git 只在本 clone（D:\dev\lingxi）内跑**：永远不要对 `\\...\SSD\lingxi`
   工作树执行 git 命令（含"只读"的 status/diff——SMB 视角的 mode 信息失真，
   会出幻影改动，教训见 §9 2026-11-03 追记）。资源管理器浏览随意；
   `git push`（updateInstead）是唯一合法的跨机操作
7. **Cargo.lock 不提交**（2026-11-04 win 侧增补，配套 §8.1 兜底行）：win-gnu 下
   cargo 依赖解析可能与 Linux 侧有差异，测试后 lock 有变动就提交前还原
   （`git checkout -- Cargo.lock`）；锁文件权威版本归 Linux 主线
8. **本机 exclude 条目**（2026-11-24 win 侧增补，主人同日定案）：精简轮 ba1430b
   起共享 `.gitignore` 不再忽略 `win/pime-src/`、`win/dist/` 等（Linux 机上无
   这些路径）。这两条在 Windows 工作副本是活路径——`win/pime-src/`（PIME 源码树
   2600+ 文件）、`win/dist/`（打包输出）——**clone 后把它们写进
   `.git/info/exclude`**（本机生效、不入库），否则 `git status` 冒出大片未跟踪
   文件、`git add -A` 会误提交。**共享 `.gitignore` 不恢复这些条目**（主人定案：
   精简轮删了就删了，不朝令夕改，后期确有需求再议）。同批里的
   `data/learned.dict.yaml`（学习数据旧落点，2026-11-05 起已迁 XDG）已于
   2026-11-24 清除

### 3.5 双机打字数据同步（2026-11-19；2026-11-24 改两侧对等；2026-11-28 起清单只剩学习计数）

学习计数（learned.dict.yaml）两机各自积累——**不是系统词库**，词库两机同源
（原同步清单里的 memory.jsonl 用户记忆已随 2026-11-28 ⇥ 续写撤除出清，
FEATURES §4 A14）。两台机平时都在用、数据同时在变，所以**没有上传/
下载，也没有哪一步用一台的数据覆盖另一台**：任一机器随时跑一次「同步」=
停服 → 把对方上次导出合并进本机（幂等：次数取较大值，本机只增
不减）→ 把本机最新导出给对方 → 拉起后端。先在哪台跑、各跑几次都不丢数据。
合并本体两侧同一个命令 `lingxi-server sync-merge <对方导出目录> <本机导出目录>`。

- **Windows**：双击 `\\dw-PC\SSD\lingxi-sync\sync-win.cmd` → 菜单
  「同步」（读 `to-win\`、写 `from-win\`；自动停 lingxi-server.exe、合并、
  导出、裸起后端；IP 变了改 sync-win.ps1 顶部 `$Hub`）；
- **Linux**：跑 `lingxi-sync`（读 `from-win/`、写 `to-win/`，详见 USAGE.md §6c）。

> 2026-11-24 前是三步流程（Windows 上传 → Linux 合并 → Windows 下载），其中
> Windows「下载」是拿 Linux 导出直接覆盖本机文件——上传到下载之间 Windows
> 新学的会被盖掉，已撤。

不同步：commits.log / cloud-*.conf（配置不跨机）；
overrides.dict.yaml 走 git 两机同源（本 clone `data\overrides.dict.yaml`
构建时自动生效；2026-11-19 起亦接受
`%LOCALAPPDATA%\lingxi\overrides.dict.yaml` 与 `LINGXI_OVERRIDES` env）。

## 4. 给 Windows 端 agent 的工作守则

### 4.1 角色边界

| 你（Windows 端）能做 | 不要做 |
|---|---|
| 读代码/写文档/改注释/写测试用例草稿/review | ❌ E2E/addon CMake/ctest（需 Linux 实机 fcitx5） |
| **Rust workspace 构建/测试**（W1 起：`cargo test`/`build --release`） | ❌ 动 `addon/`（fcitx5 专属）并期望在 Windows 验证 |
| 读两侧源码定位疑点、把验证口径写进 ROADMAP 疑点行（随同步在对端机器可见，主人直接在那测） | ❌ 跨平台代验（2026-12-07 主人立规）：实机验证=主人亲手，win↔Linux 不得互验、不代按、不预热被测环境；agent 只记录+交接+等结果 |
| 在 `win/`（未来目录）写 Windows 前端代码 | ❌ 方向性决策（选型/优先级/里程碑取舍归主人） |
| 起草 AI_PLAN-WIN.md 供主人审 | ❌ 未经主人确认直接大改共享代码 |

### 4.2 提交规范（仓库既有惯例）

- commit 消息：**中文要点列表**，首行概述 + 逐条列出改动
- 只 commit 你负责的文件；push 前确认基于最新 master
- 文档类变更与代码变更分开提交
- 变更记录以 git log 为准（CHANGELOG 已退役为指针，2026-11-29；
  `docs/history/` 归档机制已于 2026-11-22 废止）

### 4.3 开工前必读顺序

[AGENT-DOC-RULES.md](AGENT-DOC-RULES.md)（文档工作守则，两端通用）→ 本文档 →
[AI_PLAN.md](AI_PLAN.md) §5（里程碑与验收）→ [ARCHITECTURE.md](ARCHITECTURE.md)
（组件与协议）→ 计划对应的 history 规格稿。改协议前必须读
`server/src/protocol.rs` 头注释（行分隔 JSON，向后兼容是硬约束）。

## 5. 跨平台移植现状（2026-11-03 W1 完成，Windows 侧实测）

| 层 | 体量 | Windows 可构建性 | 说明 |
|---|---|---|---|
| `core/`（拼音引擎） | 大头 | ✅ 零平台耦合 | 直接编过；词典目录 `LINGXI_DICT_DIR` / `%LOCALAPPDATA%\lingxi\cn_dicts` |
| `server/`（协议/AI/语音） | ~8.2k 行 | ✅ **W1 已跨平台** | `ipc.rs` 门面（Unix socket ↔ 命名管道）+ `paths.rs`（XDG ↔ %LOCALAPPDATA%）；语音录音引擎级测试 unix 门控 |
| `cli/` | 小 | ✅ | 纯引擎查询（cli 包 2026-11-07 已退役） |
| `addon/`（fcitx5 C++） | 1.6M | ❌ 不可移植 | Windows 无 fcitx5 宿主，前端走 TSF 重写（W2） |
| `scripts/`（bash 安装/启动） | 916K | ❌ 重写 | Windows 用服务/注册表/启动项那套（W4） |

**W1 实测基线（2026-11-03，stable-x86_64-pc-windows-gnu）**：

- `cargo test` 全绿：core 26 + m1_acceptance 1（无词库自动跳过）+ server lib 93
  （12 个语音引擎级测试 unix 门控）+ server 集成测试等，共 **125 项**
- `cargo build --release` → `lingxi.exe` / `lingxi-server.exe`（bench-llm 已随 2026-11-26 整句撤除退役，FEATURES §4 A13）
  （lingxi.exe 随 cli 包 2026-11-07 退役；本行及上行为 W1 当时基线记录）
- 命名管道实测（PowerShell `NamedPipeClientStream` 真实客户端）：ping / query /
  commit / learn_status / 垃圾输入错误形态全链路正确；重复实例守卫生效
- Linux 侧零行为变化：`cargo check --target x86_64-unknown-linux-gnu` 过
  （交叉类型检查；unix 路径字节级不变，XDG 优先级、/run/user/socket 清理照旧）

工具链备注：rustup `stable-x86_64-pc-windows-gnu`（用户级安装、自带 MinGW
链接器、免管理员）。MSVC Build Tools 等 W2（TSF C++ 前端）时再装；届时
`cargo check --target x86_64-pc-windows-msvc` 应当直接通过（本仓库无平台 crate）。

## 5.5 launcher-less 架构（2026-11-06 定案 ③+R3，PIMELauncher 退场）

```
各应用 DLL（管道名 \\.\pipe\<user>\PIME\Lingxi）
      │  message-mode pipe，JSON 一问一答（seqNum），协议与旧 launcher 逐字节同
      ▼
pythonw pipe_server.py（常驻；HKCU Run 'LingxiIME' 自启；日志 %LOCALAPPDATA%\PIME\Log\lingxi-pipe-server.log）
      │  每连接=一会话（原 clientId 信封随 stdio 传输消亡）
      ▼
lingxi-server.exe（Rust，\\.\pipe\lingxi；env 代际治理见坑②闭案）
```

- `pipe_server.py` 在 `win/pime/lingxi-module/`（经 junction 部署，改它免提权）；
  SDDL 复刻原 PipeSecurity.cpp（AppContainer 应用可连）、
  FILE_FLAG_FIRST_PIPE_INSTANCE 单实例、WER 崩溃自愈 + 60s 请求看门狗
  （RaiseException 硬崩触发 RegisterApplicationRestart）
- DLL 侧改动收敛为单一合并补丁 `pime-1.3.0-lingxi.patch`（2026-12-08 8a66491
  把旧 5 件套合并重生成：管道名 Launcher→Lingxi + 3s 有界重试 + getPipeName 修复 +
  attachCaretRect + DPI/YaHei UI 修复，零 PIMELauncher 路径；`libIME2` PMv2 补丁
  另留单件）；x64/x86 双架构均从源码构建
- 部署：`deploy-elevated.ps1`（一次 UAC：双架构 DLL rename-copy 进 PF，step0
  单代回收上一代 .stale）→ `deploy-user.ps1`（Public 影子 DLL rename-copy +
  .old 单代回收 + HKCU Run + 杀老链 + 弹 ctfmon 系）；日常重启后端用
  `restart-ime.ps1`
- 杀 ctfmon 会重置输入法选择回微软拼音（已知假故障，Win+空格 切回）
- 探针：`probe-pipe-server.py`（冒烟：init+单键）、`probe-spawn-server.py`
  （两键触发 server spawn 链）、`probe-server-direct.py`（直连 Rust server）
- 尸体零残留（2026-11-07 收尾）：PF 根已无 launcher，历代 .stale/.old 两轮
  清零（cleanup-pf-stale.ps1 + 排程开机删），部署脚本单代回收不再累积；
  回退官方版 = 重跑官方安装器。尸体被厂商进程锁死时（联想 LeASWpTip/lxwp
  握普通句柄，模块枚举不可见）：Restart Manager API 按路径查持有者，不可杀
  者写 PendingFileRenameOperations（HKLM Session Manager）开机删

## 6. Windows 移植路线（总览，细则见 AI_PLAN-WIN.md）

原则：**同一仓库、平台目录并列、差异条件编译**。骨架、阶段划分与现役进展以
[AI_PLAN-WIN.md](AI_PLAN-WIN.md) 与 [FEATURES.md](FEATURES.md) 为准：

| 里程碑 | 内容 | 依赖 | 状态 |
|---|---|---|---|
| W1 | server 跨平台：Unix 调用 cfg 门控，Unix socket ↔ named pipe 同协议 | W0 | ✅ **2026-11-03 完成**（W0 选型未走正式稿，按本文件既有路线直接实施） |
| W2 | TSF 最小可用：字母直通 + 候选窗 + preedit（对齐 M2 能力） | W1 | ✅ **转 PIME 托管路线交付**（2026-11-04 起，见 [AI_PLAN-WIN.md](AI_PLAN-WIN.md) §5/§6；自研 TSF `win/tsf/` 废弃存档；现役 launcher-less v0.4/v0.5） |
| W3 | AI 增强/语音对齐（llama.cpp/whisper.cpp Vulkan 核显版；**LLM 方案见 §6.2**） | W2 | ✅ **A9 逐键重排（11-22）+ A24 语音恢复（12-08）已落地**；整句/续写/记忆已随 A13/A14 撤除，F9 语音编辑搁置 |
| W4 | 安装器/自启/配置层（对应 Linux 侧 install.sh + autostart + environment.d） | W3 | ✅ **绿色部署包 v0.4.0 + junction + HKCU Run 自启**已覆盖自机部署；正式安装器/自更新/签名定案不做（AI_PLAN-WIN §6.4） |

W1 落地形态（server 侧）：

- `server/src/ipc.rs`：IPC 门面。`Listener`/`Stream` 两侧同构（bind/incoming/
  connect/set_read_timeout/peer_label）；windows 为零 crate 依赖的 kernel32 FFI
  （字节模式命名管道 + overlapped I/O 实现读超时与 EOF 语义对齐）。
  默认端点 `\\.\pipe\lingxi`；`--socket` 参数带不带 `\\.\pipe\` 前缀都收
- `server/src/paths.rs`：状态/数据目录（unix XDG 行为逐字节不变；
  windows `%LOCALAPPDATA%\lingxi\`，commits.log/memory.jsonl/enhance.cache/voice；
  memory.jsonl/enhance.cache 写入已随 2026-11-28 A14 撤除，存量=档案）
- `core/src/config.rs`：`dict_dir()` 支持 `LINGXI_DICT_DIR` 覆盖；
  windows 默认 `%LOCALAPPDATA%\lingxi\cn_dicts`（2026-12-04 起该路径是
  **junction → `D:\dev\lingxi-dicts`**：词库实体在 D 盘便于管理/复制，老路径
  透明重定向、既有工具零改动；目录内 `README.md` 有布局/回滚/换机说明）
- `voice.rs`：kill/进程组/setsid/parec/arecord/0600 权限全部 `#[cfg(unix)]` 门控；
  windows 录音待 W3（WASAPI），`LINGXI_VOICE_RECORD_CMD` 显式命令两侧可用；
  语音引擎级测试（shell 脚本桩）unix 门控，纯逻辑/HTTP 桩测试双平台跑

移植时的关键差异清单：IPC（✅ W1）、
进程管理（✅ W1：unix 进程组 kill 保留，windows 直接 kill 主进程）、
热键（fcitx5 键处理 → TSFKeyEvent/全局热键，W2）、
悬浮面板（GNOME 扩展 → Win32/HWND 悬浮窗，W2+）、
桌面通知（org.freedesktop.Notifications → Windows Toast）。

### 6.1 W2 选型建议（2026-11-03 Linux 侧评估；**TSF 直写后转 PIME 托管**，见 AI_PLAN-WIN §5/§6）

> 本节为 2026-11-03 的选型过程记录。最终 W2 走 **PIME 1.3 托管**（自研 TSF 直写
> 试错后放弃，`win/tsf/` 存档），当前形态与进度以 [AI_PLAN-WIN.md](AI_PLAN-WIN.md) §6 为准。

**建议：TSF 直写**（W1 已验证 Rust/IPC 层跨平台，"薄前端+全智 server"路线成立）：

| | TSF 直写（建议） | Rime/Weasel 二开 |
|---|---|---|
| 架构契合 | 薄前端+全智 server；fcitx5 addon ~1200 行逻辑照搬换 TSF 壳 | Weasel 内建"引擎=librime"假设，换 lingxi-server 要动脊柱 |
| 依赖链 | 零第三方（COM 系统自带） | 整个 librime C++ 构建树 |
| 工作量边界 | W2 最小集（字母直通+候选窗+preedit）清晰，微软有官方 IME 样例 | 改造点散在他人代码里，读码成本高 |
| 长期演进 | 完全掌控（悬浮面板/语音深度定制都要走这层） | 受 Weasel UI/框架约束 |

**旁支**：Windows 语音线（W3+）可走 OpenTypeless 式"全局热键+录音+文本注入"，
**不需要 TSF**（有先例）——TSF 只服务打字输入，W3 成本大降。

拍板方式：主人对任一侧 agent 说"W2 按 TSF 直写走"（或另选并说明理由）→
该侧起草 `docs/AI_PLAN-WIN.md` 方向稿 → 另一侧审 → Linux 侧出实机验收线。
**在哪台机器拍都行，结果落进 AI_PLAN-WIN.md 即生效。**

> **2026-11-03 已拍板：TSF 直写。** 方向稿 [AI_PLAN-WIN.md](AI_PLAN-WIN.md)
> 即日生效（主人确认双侧同一人，取消跨机审稿环节；W2 全程 Windows 本机实施，
> 里程碑完成后推侧分支合并）。

### 6.2 W3 本地大模型方案（2026-11-03 Windows 侧实测定案）

**定案：llama.cpp 官方预编译（Vulkan，核显）+ 官方 GGUF（ModelScope 下载）+
`LINGXI_LLM_URL` 接入，lingxi 侧零代码改动。**

- 实测：Ryzen AI 7 H 450 + Radeon 860M（gfx1150）+ 32GB。llama.cpp b12058
  Vulkan 版 35MB 免编译（落位 `~/models/llama-cpp/`）；Qwen3-1.7B Q8_0 全量
  offload 核显 ~30 tok/s；用 `enhance.rs` 原版 prompt 实测整句转换 **0.3s**、
  拼音→中文正确。下载源 ModelScope 实测 24 MB/s
- **联想小天预装模型不可复用**（排查定案）：其 GGUF 为联想私有量化格式
  （每 64 元素 33 字节 ≈4.125bpw + 占用废弃 type id 4，现代 llama.cpp 拒载，
  自家 X-Engine 是老 fork 才能读，无对外接口）；ONNX 份依赖 onnxruntime-genai
  且无 Rust 绑定。放弃复用，原文件留档 `~/models/Qwen3-1.7B-ia_q40.gguf`
  （解析工具 `~/models/gguf-inspect/`）
- **NPU 不作主力**：llama.cpp 无 NPU 后端（XDNA backend 仍是 feature request，
  本机仅驱动、无用户态运行时栈）。现实路径为 AMD Lemonade Server（OpenAI
  兼容，支持 NPU+核显混合）留作**可选实验**——接口与 `LINGXI_LLM_URL` 兼容，
  需要双模型分置（如整句 @ 核显 + 整理 @ NPU）或纯电池低功耗场景再启用
- W3 实施注意：① Qwen3 系默认开思考模式，请求须带
  `chat_template_kwargs.enable_thinking=false`，enhance.rs 当时未处理
  （后已补，见 FEATURES §1.1 `enable_thinking=false` 修复）；
  ② 模型档位对齐 Linux 侧 4B 定案（1.7B 实测"3 候选"指令遵循差，只出 1 行）；
  ③ 语音侧 whisper 模型与联想 STT（ONNX）互不通用，仍走 whisper.cpp ggml 格式

## 7. 两台机器的角色分工

| | Linux 主机（dw-PC） | Windows 电脑 |
|---|---|---|
| 角色 | 生产环境 + 构建/实机验收中心 | 阅读/编辑/文档 + Windows 前端开发（现役 win/ 目录） |
| 工作副本 | /home/dw/lingxi（软链 → SSD） | 独立 clone（如 D:\dev\lingxi） |
| 构建 | ✅ 全部 | ✅ win/ 目标（本机即实机，W2 起） |
| git push | 可（中心在本机） | 可（updateInstead 已配） |

## 8. 两侧源码独立与吸收纪律（2026-11-04 主人定案）

> **⚠️ 2026-11-22 口径更新（主人拍板）**：两侧源码保持独立，但**可以有共用
> 源码（避免重复）**——允许 Linux 侧定期 `git merge win-main` 把共享源码吸收
> 进 master（win/** 在 master 正常跟踪，首例 03e39ef）。下文"禁止 merge
> win-main"与 §8.2 checkout 法自此作废为历史记录；归属表与 8.3 提案通道不变。

主人三条规则（2026-11-04 原文定案；②的"禁 merge"部分 2026-11-22 起由上方提示取代）：

1. **Linux 侧仓库源码为主**；win 侧的改动是 Windows 端的，需要和 Linux 侧区分。
2. **Linux 侧可以吸收 win 侧的思想，但不能直接接受合并 win 侧的源码**；两端项目
   功能允许有差异。Linux 侧不得修改 win 侧提交的源码，win 侧同理。
3. **两端保持相对独立**，功能允许有差异，清单与差异标注见
   [FEATURES.md](FEATURES.md)。

### 8.1 源码归属

| 范围 | 归属 | 对侧权限 |
|---|---|---|
| `win/**`（pime / llm-config / tsf 存档） | Windows 端源码 | Linux 侧**只读**：不改、不建、不删 |
| `addon/` `core/` `server/src` `data/` | Linux 主线源码 | win 侧**不改**（见 8.3 提案通道） |
| `docs/**`（含 AI_PLAN-WIN、AI_RESEARCH、本文） | 共享思想层 | 两侧均可写；同步用 checkout 法（8.2） |
| 其余一切（`cli/` `patches/` `scripts/`、根目录 Cargo.toml/.gitattributes 等） | Linux 主线源码（**兜底**，2026-11-04 win 侧增补） | 未明列者一律按此行：对侧**只读**，需求走 8.3 提案通道 |

### 8.2 吸收操作（Linux 侧执行，每轮吸收记录来源 SHA）

```bash
git fetch --all
git checkout win-main -- <docs 文件>   # 只 checkout 思想层，禁止 merge（2026-11-04 前分支名 win-incoming）
git commit                                  # 提交注明 "@win-main <SHA>"
```

- **禁止 `git merge win-main`**——会把 win 源码带进 master。
- 源码类思想 → 在 [FEATURES.md](FEATURES.md)「待吸收思想」登记，实现另开任务，
  按 Linux 侧代码风格自行落地。
- 截至 2026-11-07 已吸收至 **win-main 91641fd**（master e13ac2e 首轮全量、二轮吸收 e381cf2 规则增补
  至 2821de8、改名后 0d66645/6dc66cf/ce45909/68fe3d3/e8b4318；2026-11-06 win 全量同步合并 master f204c72 + 新增 62d6edd→e0e32df 五提交；2026-11-07 两轮：吸收 f1edcaf→e3b0fb5 的 docs 层，再吸收 6acb216/91641fd 尸体治理收尾落档（§5.5 部署/回退现役形态 + §9 记录 + CHANGELOG 条目；ROADMAP 重复标题行 win 已自修与 Linux 收尾轮重合，无需取）；win/** 归属内自理提交不吸收）。

### 8.3 win 侧对共享源码的需求 → 提案通道

win 侧为支持 Windows 需要改 `server/src` 等共享源码时（存量 W1/W3 改动已在
win 分支，保留不动）：新增需求**不在 win 分支直接改**，登记到
[FEATURES.md](FEATURES.md)「待吸收思想」（反向提案），由 Linux 侧在 master
实现后，win 侧经 `git merge origin/master` 获取。存量 win 分支上的共享源码
改动（enable_thinking、taskkill 树杀等）Linux 不采纳源码、只采纳思想。


## 9. 状态变更记录（定案摘要）

> 2026-11-29 起改为定案摘要：只记**定案+原因**与跨机协作仍需知道的操作事实。
> 逐条过程日志在 git 历史（`git log -- docs/WINDOWS.md`，原文于本日收缩时移入）。

- **2026-11-03 W1 跨平台改造完成**：named pipe 门面/数据目录/词典路径平台化；
  工具链 stable-gnu（免 VS 免管理员）；Linux 侧零行为变化。
- **2026-11-03 协作通道定案**：主机名/mDNS 不可解析、仅 IP 直达；凭据与
  safe.directory 按目标地址存（换 IP 要重建，§3.3）；SMB 权限位失真产生幻影
  mode diff——**Windows 侧 git 只在本 clone 内跑**；updateInstead 在 SMB 通道
  不可用 → **推侧分支 + Linux 侧 ff 合并**（§3.2）；.sh 执行位经 SMB 会丢，
  Linux 侧推送后复查。
- **2026-11-03/04 合并模型重定（主人三规则，§8）**：master 只吸收思想层、win
  源码不并入；win-incoming 转持久主线，11-04 改名 **win-main**。
- **2026-11-03/04 W2 TSF 直写试错 → 否决转 PIME 托管**：注册必须一次性管理员
  +分类双向索引+HKCU 档案两处才可见，且 CTF 从不实例化自研 DLL（注册配方对照
  Weasel 全对仍不加载）——成本过高，代码存档 `win/tsf/`（踩坑全文在 git
  历史）；流程简化=双侧同一人、取消跨机审稿。
- **2026-11-03 W3 定案**：llama.cpp Vulkan 预编译 + Qwen3-1.7B @ :8080（NPU 无
  llama.cpp 后端不作主力；Lemonade 留实验）。
- **2026-11-04 W3 两批上线与 AI 开关沉浮**：记忆+整句上线当日主人判「没啥用」
  默认关，次日 A/B 重开——**记忆反馈增益实证真实**（few-shot 说你的口癖 vs
  通用句），但词库接管后同句去重会吃掉整句（"ready 无 AI 行"≠失效）；
  PIMELauncher 孤儿 server → server-gen.json 代际治理（已随 A14 退役）。
  第二批语音上线（录音器三坑钉死源码注释；taskkill /T 树杀 + raw_arg 两补丁）。
- **2026-11-07 Alt+N 撤除跟送**：修饰键合成实机不可靠，整句唯一选法=点选。
- **2026-11-22 A9 吸收定案**：win=独立 1.7B 自启；Linux=不设独立小模型、重排走
  :8080 现役大模型（主人拍板，4B/35B 已够）；A7 链序差异纯配置恢复。
- **2026-11-22 精简轮合并口径更新**：两源码独立 + 共用源码可定期 merge
  win-main 进 master；docs/history/ 移除（归档机制废止）。
- **2026-11-26 A12 逐字确认两端闭环**：生僻词/人名整串池全是单字拼凑垃圾、
  无从单选（主人点名）——共享源码前缀候选块 + 两端前端。
- **2026-11-26 A13 撤 AI 整句（两端闭环）**：主人实机判定没用处；**勿合回**。
- **2026-11-28 Samba 换网段**：旧网段地址 → **dw-PC**（凭据按地址存，
  须对新地址重建会话，§3.3）。
- **2026-11-28/29 A14 撤 ⇥ 续写+用户记忆（两端闭环）**：主人实机判定鸡肋；
  server-gen 代际机制/AI_ENHANCE 开关连带退役；**勿合回**（同 A13/assoc 纪律）。
- **2026-12-03 候选不修剪定案**：主人三原则——先查词库（整串命中的词库词
  必进候选、不被剪）/ 词库没有的逐字选（单字全量可翻）/ 不修剪；起因=修剪让
  很多词打不出来（FEATURES §2.1、A15）。
- **2026-12-03 合并轮待办**：Linux 实机验证 Shift 标点（ROADMAP #21）——Linux
  侧问题到 Linux 侧验证，确认前 win 侧不凭代码推断改 addon。
- **2026-12-04 A15 候选不修剪 win 落地**（在役已换版，旧 exe 留
  `lingxi-server.exe.pre-noprune-1204.bak`）：整串路径分词库层/组合层、质量
  过滤只清组合层；单音节全量返回；首音节其余有字频单字带 `partial` 追加在
  列表末尾（逐字块本身不变）。连带=精确命中排在补全/cut 回退之前，取舍待
  主人实机确认（ROADMAP #22）；win 前端管道读改分块（`readline()` 逐字节读）。
- **2026-12-04 合并轮待办（Linux 侧，到 Linux 侧验证）**：重编安装 server 即
  生效、**addon 不动**（按代码读：逐条 `partial` 驱动、页数按实际长度算）；
  跑 E2E 并核对 cargo 基线（A15 新增 11 例，预期 172）；实测大回包（`yi` 823
  条）下的逐键延迟与候选窗翻到底；结果记回 FEATURES §1「候选不修剪」行。
- **2026-12-04 词库 v3 清洗（win 落地）**：主人点名整理词库（收录垃圾日积月累）。
  搜狗层**整层撤除**（34.9 万独有词=小说标题/机构全称/店名/4 字截断碎片/人名，
  权重是伪频率——`shijie` 桶被 十姐/弑戒 挤占即根因；术语/地名 base 已覆盖）；
  core 删人名/破句/书影名/标题/歌词/机构/长句 24,407 条（人名口径=主人「人名也删」；
  古诗/俗语成句保留；学习词 weight>=100000 恒保留）。2,272,769→1,898,783 条。
  **合并轮待办（Linux）**：跑 `scripts/dict_tools/clean_dicts.py --apply` 重放
  （ROADMAP #23、INSTALL §2.2；`--check` 口径换 1,898,783）。备份
  `cn_dicts.pre-v3-1204.bak`，删除清单 `cn_dicts/clean_removed_v3.tsv`。
- **2026-12-04 词库实体迁 `D:\dev\lingxi-dicts`**（主人点名便于管理/复制）：
  `%LOCALAPPDATA%\lingxi\cn_dicts` 改为 junction 透明重定向（server/脚本/绿色包
  零改动，实测 diagnose 走老路径正常）；三组备份收进 `bak/`（pre-v3-1204=
  v3 回滚点 / pre-v2=8 源文件 / pre-8c56ed0），删除清单随迁，目录内 README.md
  记布局/回滚/换机。换机拷贝直接拷 `D:\dev\lingxi-dicts`；junction 为本机布局，
  目标机可设 `LINGXI_DICT_DIR` 或同样建 junction。
- **2026-12-06 Linux 侧词库实体对齐迁 `/mnt/SSD/lingxi-dicts`**（与源码真身
  `/mnt/SSD/lingxi` 平级，对应本条 D:\dev 布局）：`~/.local/share/lingxi/cn_dicts`
  改 symlink 透明重定向（代码/脚本/E2E 零改动，Samba 下 Windows 可直接访问）；
  overrides/学习数据/voice 留在数据目录不随迁（与本端 overrides 不进 D:\dev\lingxi-dicts
  同口径），实体位置说明见 INSTALL.md §2。
- **2026-12-06 win 同步轮（吸收 A17–A23 批次）**：origin/master 19 提交快进合并
  （勿合回抽检净：win/ 零改动、A13/A14 撤除功能无回流）；win-gnu cargo 179
  实跑全绿 + test_logic 全过；在役换版（rename-copy + spawn-server-now.py 裸起）
  + 生产链路冒烟过。A20 中英混输/A21 V 模式随 merge 默认生效（协议 serde default
  向后兼容，win 前端零改动）；A19 句尾联想/A22 筛选默认关，主人实机验收待做；
  A23 win 无语音不适用。裸 WaitNamedPipeW 探测间歇 PATH_NOT_FOUND=已知探测坑
  （生产链不受影响，冒烟走 probe-pipe-server.py 全链）。
- **2026-12-07 win 前端落地 A18/A19/A21/A22 + conf 开启**（主人点名「A22 默认开」，
  拆出前端缺口后同日补齐）：ime_lingxi 补 assoc_next/assoc_remove/vmode_query/
  learn_remove/override_boost 五 op 接线——联想窗复用自绘候选窗（拼音行=「联想」，
  数字 1-9/分号空格选首位链式/Shift+1..3 删个人对/Esc 字母清窗，A22 两阶段
  tid=2 轮询 350/250ms）；A21 V 模式全拼限定（双拼 v=合法声母键位让位）、Enter
  原样上屏 silent 不进学习；A18 删词 input 取全量键文（对齐 commit 学习键）。
  test_logic +14 例全过 + 实机链式冒烟过。本机 conf 拨「句尾联想=1/联想筛选=1」
  对齐 Linux 生产；en_words.tsv 从 Linux 词库共享拷入（A20 生效 hello→hellos）。
  **取舍**：组合态 Shift+数字从标点改 A18 键位（Linux 同款）——组合态省略号
  （Shift+6→……）让位，独立态照旧；A17–A22 语义差异逐条登记 FEATURES §2/§4。
  教训一笔：_reset 曾误清 assoc_tail 配置缓存致 keyup 联想静默失效（缓存只随
  query 刷新，Linux 同款）。
- **2026-12-07 两端功能对账轮**（主人点名「功能上和 Linux 侧还有差异」）：git diff
  证共享代码层零差异，差异全在前端面——addon 全键位 switch 分支 × op 面
  （client_.* vs ime_lingxi transact）逐条对照，补齐 3 处：组合态分号=上屏首选
  并进联想窗（A19 二轮语义；mspy 分号 ing/V 态分号标点排除同款）、组合串上限
  50→64 对齐、小键盘 +/- 翻页；核实既有登记仍准确（标点多候选面板=R2 提案、
  语音链=win 有意退役、server 健康 notify=小项未立项、KP 方向键=VK 同码天然
  对齐）。test_logic +3 例（72-74）全过、44 例按分号新语义改判。对账口径可复用：
  共享层 diff 归零 → 键位分支逐条对照 → 差异归类「有意(已登记)/真缺口(补)」。
- **2026-12-07 A19 词库降噪（主人实机拍板「过于活跃」，六轮「实机再定」销账）**：
  三案选 B「词库只留强搭配」——`assoc_after` 门槛参数化（InputCfg::
  assoc_dict_min_weight，input.conf「联想词库门槛」**缺省 5 万**：生日快乐
  58750 过、生日蛋糕 2 万拦；写 10000=常弹口径），个人邻接对/学习词条
  f64::MAX 旁路不受影响，A17 中途联想恒 1 万不变；win-main 落地（server 侧
  共享代码，Linux 合并轮吸收），win-gnu 181 实跑全绿，在役换版+实机验证
  （门槛拨动往返/conf 还原字节级核验/学习层「花开花落」恒在）；E2E「生日→
  快乐」断言在 5 万档存活，Linux 零破坏。观察一笔（非缺陷）：A22 筛选缓存按
  prev 词键跨门槛状态复用，探针连跑时序混乱属预期。
- **2026-12-07 A19 降噪二「单字不弹」**（词库门槛换版后主人仍觉吵，实测 19/20
  常用词弹=个人层成主源；「次数门槛」方案先证伪弃用——commits.log 分析
  ≥4 次门槛仍 10/20 弹）：三案选 A 按上屏词长分层——InputCfg::
  assoc_min_popup_len 缺省 2，protocol assoc_next 字数不足拒发（items 空
  =不弹窗；挖掘/学习照常，assoc_remove 仍认得边）。win-gnu 183，在役换版
  +实机复测（单字 10/10 全静、双字词 9/10 照常、样本弹出率 95%→45%）。
  **Linux 合并轮待办一条**：E2E A19 四轮删对用例 prev「打」改 ≥2 字对
  （单字现被拒发，「个人对在场」断言会挂）；链式选到单字联想词即自然收链
  （两端同语义，addon 零改动）。
- **2026-12-07 A19 九轮·A17×A19 互斥**（主人实机：xiankan 选中「闲看庭前
  花开花落」后联想窗滞留「庭前花开花落」=刚上屏词的剩余部分）：根因=学习层
  整句挂全拼音键（Linux 同步来的），前缀选中提交只带已打前缀（observe 按
  canonical_input(input) 记键），assoc_next 拿前缀查成组词音节对齐拆出整句
  剩余发回；修=assoc_after 返回源词列（4 元组），protocol 跳过源头=刚上屏
  词条目——正常成组词（生日快乐→快乐，源词≠上屏词）不受影响。win-gnu 184，
  换版+探针复验（xiankan→空池、降噪 9/20 不回退）。**换版脚本坑一笔**：
  swap 脚本 taskkill 后定值 sleep 800ms 不等句柄释放，Move-Item 翻车、在役
  仍是旧二进制且 spawn 把旧的拉起来——已改轮询等退出+未退即 abort；另探针
  连出 no pipe 时先查管线名反斜杠是否被 bash heredoc 吃层（含 \\.\pipe\ 的
  文件一律 Write 工具写）。
- **2026-12-07 A19 十轮·候选收单字 + 组合层 partial 三档**（主人实机三连报：
  「生日→快乐→的」「houxuank 选候选框后联想出词」「nuanshuip 出拼字组合
  暖水平」）：①候选收单字=「单字不弹」延伸到候选侧，assoc_next 候选文本同过
  「联想最短词长」门槛（的/词 类剩字与兄弟延伸不再下发，挖掘/删除照常）；
  ②组合层三档硬分（共享 core，A15 域）：diagnose 实测「暖水平」=学习层暖
  （+10 万/条加成）+partial 边「水平」（p 只打半个音节权重全额计入），ln 和
  差 ~18 nat、分数惩罚不可靠——组合层改 certain（cut 回退+精确组合）→
  ext1（partial 单单元真词延伸，**豁免修剪**=词库整串命中的 partial 形态）
  → phantom（partial 多单元拼字组合垫底）三档，档内分数序；zhongg→中 首位
  由 certain 档结构性保住；真词暖水瓶 1 字节尾被过冲规则挡（3+ 音节末音节
  需 ≥2 字节），打 nuanshuipi 可达。实测：暖水平 #0→#19（在池不剪）、
  zhongg→中 #1、生日→快乐 链式不回退、快乐→的/候选框→词 均空。win-gnu
  186（+2）。**换版脚本 taskkill 一次静默失败**（abort 护栏拦住，手动杀后
  重跑即过，根因未明）——脚本已补 taskkill 输出可见。
- **2026-12-07 A19 十一轮·仅个人搭配才弹**（主人点名 Linux 六轮记档备选
  杠杆落地；同轮查明「暖水平」**不在个人词库**——learned.dict.yaml 无条、
  内存学习条目已随 force-kill 丢弃，全拼 nuanshuiping 下它是引擎拼字组合、
  真词暖水瓶 #0 后的第 1 位）：assoc_next 个人邻接对为空即不下发（词库层
  不再独立触发弹窗），个人触发时词库层补位（个人排前）；实机数据=生日→快乐
  个人对 count 5 照常弹、快乐→的 count 3 开闸但单字候选被降噪三拦除→静默、
  候选框→词 count 1 不过线→静默。win-gnu 187（+1）；换版 2887942 bytes。
  **E2E 合并轮待办 +1**：A19 弹窗用例需先种个人邻接对（词库层不独立弹窗）。
- **2026-12-07 A15 补强·真词命中在场拼字组合不装配**（主人「nuanshuiping 还出
  暖水平」+「有大模型怎么还出无意义词」）：词库整串真词命中在场时组合层只留
  A17 联想边路径（整句/长词联想不可弃，xiankan→闲看庭前花开花落 探针保活），
  拼字组合（暖+水平 类）整体不装配——实机 nuanshuiping 首页=暖水瓶+逐字块，
  暖水平任何页消失；partial 尾纯组合输入（nuanshuip）不受影响。**不走 LLM
  判词**：主查询逐键路径零 LLM（<10ms 铁律）+AI 只排序不删词（删=变相修剪）
  ——确定性结构规则一并解决。query_parts 拆 4 元组（词库层/组合层/块/溢出），
  布局=词库区→块→组合层→溢出；回滚钉子=质量关保留旧形态。win-gnu 188（+1）。
- **2026-12-07 Linux 手册对照复核轮**（主人给《灵犀输入法.md》「对照着检查」）：
  逐节代码坐实 win 全对齐（基本打字/翻页选词/长词联想/删词置顶/句尾联想/
  中英混输/V 模式/逐字确认/Enter 不进学习/鼠标点▸/KP 翻页/learn-status/
  diagnose/--check/引号配对——**引号配对 win v0.2 起就有**（e10f475），旧对账
  登记「成对引号直出=Linux 独有」有误）。真缺口两条：**Ctrl+. 全半角切换 win
  缺**（新发现，待排期）、标点面板 [ { < 多候选=Linux 独有（既有 R2 提案）；
  语音=win 有意退役（手册已标注 Linux 独有）。手册疑点一条：同步地址写
  `旧地址`，今日实机 ssh/SMB 均走 dw-PC——待主人核对哪边过期。
- **2026-12-07 Ctrl+. 全/半角切换 win 补齐**（主人拍板补，同日销掉复核轮缺口
  之一）：ime_lingxi.py 前端实现，语义对齐 Linux fcitx5 punctuation 模块——
  Ctrl+. 切换（带 Alt/Win 不拦=应用快捷键，英文态不涉），全角态裸字符
  （数字/未映射符号/空格）落全角形（１＠、空格→U+3000）、数字后句点同转
  全角（３．１４，句点判定跟字符形态不跟字宽）、字母不涉（进组合/大写直落
  照旧）；组合态未映射字符先上屏组合再落全角 tail（同标点路径不进学习）。
  test_logic +3 例全过；前端换版=杀 pythonw 宿主（junction 工作树，PIME 按需
  拉起新进程）。剩缺口=标点面板 [ { <（R2 提案待主人点头）。
- **2026-12-07 Ctrl+. 全/半角切换同日补后撤**（上条「补齐」作废为历史记录）：
  主人拍板「既然用不到，那就撤了」——全角=双倍宽度的上古排版格式，现代用
  不到、缺省半角已够。代码还原至补齐前（test_logic 3 例随撤），FEATURES §2.3
  登记勿重提；Linux 侧 fcitx5 punctuation 自带不受影响。
- **2026-12-07 句尾联想本机 conf 全关**（主人「弹窗有点碍事，取消这块」）：
  conf「句尾联想」1→0=回出厂默认关（当日曾开的「对齐 Linux 生产」见上方
  A19 落地条），代码零动——本功能设计即默认关、conf 即开关。前端热重载链
  实证：_assoc_on 随 query 回包刷新，无需杀 pythonw；probe-assoc-off.py
  全链 PASS（nihao 上屏后第二空格 fD return=false 透传=窗未弹；开着时同
  形态 return=true 吞键）。A17 中途联想（打一半出整句）不受影响——
  assoc_tail 只管上屏后弹窗（core 仅透传标志，engine.rs）。复开=conf 改 1
  打个字生效；分号上屏链路同一闸门（_assoc_open 唯一入口）。
- **2026-12-07 合并轮待办：ROADMAP #24 V 态乘号终验（Linux 实机，主人亲手）**：
  终验口径（按键序列/两种结果处置/win 误打 24/7 不算数）已写进 ROADMAP #24
  行，随下次源码同步在 Linux 出现，主人届时直接在那测；AGENT-DOC-RULES
  基线速查同步挂账。同日主人立规两件：①win/Linux 源码必需分开、不得互验
  （win 误打 24/7 曾险些错销本疑点）；②agent 不越俎代庖——实机验证只记录
  +交接+等结果，不代按、不提前摆弄被测环境（当日 agent 抢着 SSH 预热
  lingxi-server 即越界，该服务按需拉起本身是被测行为之一）。
- **2026-12-08 A24 win 语音恢复 + 触发键改双击左 Ctrl（两端）**：主人发起调研
  （11-22「win 不做语音」定案由主人亲自覆盖，撤除记录保留 FEATURES §2.3）——
  双击 Fn 直觉正确但 **win 键盘 Fn 固件层吞键对 OS 不可见**（主人自跑
  GetAsyncKeyState 全 VK 探针两轮 4 次按压零事件实锤，macOS 双击 Fn 靠
  Apple 软硬一体不可平移）；首拍双击右 Alt（0xA5 干净可见），**同日实机
  改键双击左 Ctrl**（主人：Alt 系高冲突易误触；VK_CONTROL 不分左右、本机
  仅左 Ctrl 键，Linux addon=Control_L+conf 键 VoiceCtrlDouble 随合并轮带）。
  win 实现=11-04 首版复活+新定案：IME 内收键免钩子免注册、SendInput
  注入上屏+前台窗口守卫、录音中单击=停/识别中单击=取消/Esc 取消、候选窗
  浮标；server=静音自动停（LINGXI_VOICE_SILENCE_STOP_MS，env 门控缺省关
  ——开口后才计时，Linux 行为零变化）+ 录音器 lingxi-rec.exe 复活
  （51e852a；Linux 重写丢失的 taskkill /T 树杀+raw_arg 两补丁补回）；
  **本地 ASR=whisper.cpp Vulkan 核显版**（本机构建 GGML_VULKAN=ON 部署
  voice\whisper\，prewarm 线程幂等拉起，13.1s 音频转写 1239ms）+ 云端链
  模型=**mimo-v2.5-asr**（cloud-asr.conf，官方同款协议实测销案；Linux
  原版待主机开机同步覆盖）。**当日主人实机验收通过（说话出字）**。
  踩坑存档：①Win32 repeatCount 首按=1，长按过滤写 `!=0` 把首按滤掉=
  双击到达（fD 日志在）却永不触发，须 `>1`；②纯修饰键转发有宿主差异面
  （Shift 可达、Ctrl 个别窗口零转发），备胎=组合热键 Ctrl+Alt+V 与 Linux
  同款；③Vulkan SDK Windows 版只有 GUI 安装器（headless 被固定确认点
  卡死），需主人手装（落位 C:\VulkanSDK\<ver>）。agent 侧已验：
  cargo 189（+VAD 纯逻辑 1）、test_logic 语音 12 例全过、生产链
  voice_start/poll/cancel op 冒烟通（录音器拉起/树杀无残留）。
- **2026-12-08 Linux 合并轮（A24 吸收 + 三处收尾修复）**：合并 win-main 10 提交进 master，
  顺手修三处隐患——①`server/src/voice.rs` 静音自动停量纲错配：`rms_of_pcm` 返回
  `0..=32767` 而 `silence_rms` 默认 `0.012` 为 `0..1` 归一尺度，reader 传未归一 `rms`
  致底噪恒判在说话，改为 `rms / 32768.0` 并补真实 PCM 单测（**win 侧随下次 merge
  重编生效，静音自动停才会在真麦克风下按期触发**）；②`addon/lingxi-addon.cpp` 左
  Ctrl 双击三边界（首击放行抬起防应用卡键、仅触发语音时吞抬起；Shift 分支同步清
  `ctrlArmed`/`ctrl_last_tap_ms`；`reset()` 补清）；③`e2e_ibus_test.py` 5 处语音段与
  `install-voice.sh` 同步适配左 Ctrl 双击。验证：cargo 202/202、ctest 2/2、E2E
  153/153（0 失败）、C1 7/7、安装自检 5/5 全过；本机 cloud-asr.conf 已是
  `mimo-v2.5-asr`。
- **2026-12-08 win 同步轮 + 两处小坑收尾**：快进吸收 `ecf19dc`（VAD `rms / 32768.0`
  量纲修复重编上役，cargo win-gnu 190/190 全绿）；同时修两处 win 隐患——①`ime_lingxi.py`
  抽 `_server_env()` 给 `spawn-server-now.py` 复用（避免换版脚本拉服漏注 A24 语音三项
  env）；②`ime_lingxi.py` 左 Ctrl 双击对齐 Linux 三边界（首击放行抬起不卡键、任意非 Ctrl
  键按下即清 `_ctrl_tap_at`、`onDeactivate` 清连击态），补 `test_logic.py` 4 组回归全过，
  重启在役 `pythonw` + `spawn-server-now.py` 实测本地 ASR `:9081` 与管道全通。
- **2026-12-09 源码复核修复轮（全仓静态审计 → 按级修复，win-main）**：复核
  P0 一项 + P1 十一项 + P2 二十项；本轮修毕 win/共享侧全部 P0/P1 与高值 P2，
  addon 侧只登记不动（双向原则，WINDOWS §9 待办 + ROADMAP #25-28）。修毕清单：
  ①**P0 模糊音定长缓冲越界**：`core/fuzzy.rs` 队列槽 `[0u8;16]` 对整串 flat
  （engine 拿 `p.flat` 判单音节，实测 20 字节即 panic）加三入口 >6 字节守卫 +
  `fold_into` 哨兵，probe 复验不崩；②**学习撇号墙丢点**：文件列改存规范键
  （`dated_entries_of` 写 canonical，seed/sync `replace(' ',"")` 两读兼容）+
  `sync::learn_key` 保留撇号（与 observe 同口径，旧 normalize+剥撇号键漂移）
  + 播种读失败拒绝覆盖写（`read_broken`）；③**语音文本不落盘补口**：`voice.rs`
  两处 `eprintln` 与 `postfix.rs` 已纠日志去文本内容只记字数（stderr 可进
  journald/文件）；max_tokens 封顶 512→4096（长听写截断）+ postfix 同口径；
  ④**vmode 时区**：裸 epoch 除 86400 是 UTC，每天 0-8 点日期/星期/时间候选
  慢 8 小时——零依赖 `local_offset_secs`（win=GetTimeZoneInformation、
  unix=localtime_r 的 tm_gmtoff；chrono 在 win-gnu 目标链 dlltool 编不过弃）；
  CN_BIG 补「亿亿」（≥1e16 曾重复挂「万亿」）；voice stop 线程 spawn 失败
  回滚 Processing 相位防挂死；⑤**M1 验收静默跳过**：守卫只认 v1 `8105.dict.yaml`
  ，v2 轮起 16 用例从未实跑——改按 v2/v3 文件名探测 + 仓库同级池兜底 +
  跳过必打日志，win-gnu 实跑全过；⑥**win 前端三 P1 + 三小项**：`_connect`
  兜住 restype=HANDLE 下的 None 失败形态；Ctrl+Shift 和弦不再误判 Shift 轻点
  （fD 分支污染 + keyup 双守卫）；`_voice_end` 收浮窗（静音自动停后不再挂
  「录音中…」）；SendInput 星形字符代理对展开、失焦清 `_pending`（防跨会话
  误上屏）、pipe_server `_read_message` 完整消息不看残留 err、`\p` 转义警告；
  ⑦**P2 快赢**：ipc.rs 管道实例补建失败不再把已连接句柄留槽（下个 accept
  短路认领=串话，置 INVALID 哨兵下轮自愈）；protocol 英文候选大小写不敏感
  去重；VERSION 2026.11.4→2026.12.9；dict parse 拒 NaN/±inf/负权重。
  验证：win-gnu cargo 198（core 77 + M1 1 + server lib 115 + bin 4 + ipc 1，
  全绿零警告；voice 云兜底用例间歇性竞态系测试内部既有，单跑恒过）、
  test_logic.py 268 checks 全过（新增 Ctrl+Shift/idle 收窗 5 组回归）。
  **合并轮待办（Linux 侧）**：①addon 两 P1（`ipc_client` MSG_NOSIGNAL、
  `applyVoiceEdit` invalid 短路）+ P2 两项（lxjson 深度闸、边界四小项，
  ROADMAP #25-28）在本侧实施；②core/server 修复随合并吸收后 Linux 基线重跑
  （预计 +8：core +4、server lib +4），三落点数字以实跑为准；③~~学习键撇号
  口径待拍板~~ **已拍板（主人 2026-12-09）：`xi'an` 与 `xian` 保持独立键
  （保撇号=墙是语义），win/Linux 两侧统一按此**——win-main 已修毕
  （dated_entries_of 写规范键 + sync learn_key 保撇号），Linux 侧经合并轮
  吸收 server 修复即达成，ROADMAP #9 口径注记已更新；旧格式行两读兼容零迁移；
  ④`test_logic.py` 与 m1_acceptance 新用例随合并跟送。
  **待办四项已全部完成（2026-12-09 Linux 合并轮）**：①addon #25-26 P1 +
  #27/#28 P2 已在 Linux 侧修毕（详见 ROADMAP 已解决行）；②Linux 基线实跑
  cargo 210（core 78 + m1 1 + server lib 126 + bin 4 + ipc 1，与预告 +8 一致）；
  ③随合并吸收达成；④新用例随合并跟送到位；E2E 两处学习列断言随新规范键
  口径适配（`shijian`/`zhuyuanzhang` 连写）。
  **当日在役换版（同日执行）**：MSVC host release 构建（--check 词典
  1,898,787 条 1236ms + M1 16/16 实跑 + 学习文件 3464 条只读全过）→
  `target/swap-server.ps1`（杀旧 pid 17724 → 原子换 → 裸起）→ 杀裸起进程
  复用 `spawn-server-now.py` 重拉（**12-08 起它已复用 `ime_lingxi._server_env()`，
  语音 env 完整零漂移——A24 期「裸起漏 env」缺口已闭，不必再绕 probe-full**，
  在役日志实证「语音输入已启用（本地 ASR :9081，云端识别链 在场）」）→
  probe-full.py 全链冒烟（init/激活/逐键组串/whisper 在场）。新 server 对
  旧格式学习文件播种正常（0 墙行逐条等价，零迁移）。
- **2026-12-09 晚修复轮（#29-31 在册项清扫，win-main）**：①#31 语音/联想筛选
  tid=2 互踩——语音轮询+瞬态收起拆独立 tid=4，收尾 cancel 只杀 4，A22 在途
  筛选不再被吞（test_logic #94 回归 8 断言，241 全过）；②#30①③④ 修毕：
  assoc_after 分段一致守卫（连写前缀相等 ⇏ 分段一致，daxian=da|xian 也
  =da|xi|an）、segment 失败起点 memo（指数→O(len×6) 语义不变）、边剪枝
  pos==0 的 partial 全覆盖豁免（ext1/phantom 档原料不再被 top-64 剪出池）
  ——三例红绿反证闭环，win-gnu 202；**#30②fill_abbrev 双拼 scheme gate
  仍在册（先量数据，动双拼日用路径须实机验收）**；③#29 补丁源修毕：
  libIME2 OnKeyDown/Up `[&]` 悬垂捕获改值捕获+verdict shared 槽（`*pfEaten`
  仅同步路回写——异步回调时 TSF 栈槽已死）、attachCaretRect 补
  selectionNum/range 守卫；两 patch 文件重生成（`--ignore-submodules=dirty`）
  +pristine 回环验证，build32/64 双架构 DLL 编译过；**部署待重编轮**（换注册
  DLL+重启 IME，实机复核）；④core 改动随下次合并轮到 Linux，E2E 需复跑
  （边剪枝豁免只影响断音节尾输入的池内容）。
- **2026-12-20 语音注入吃字修复 + 黑色悬浮胶囊（A27，主人拍板「先修复」）**：
  12-20 实测语音上屏文本英文段（windows/linux，158 字文本 6 次误组合）被自家
  拼音引擎吃进组合再自动提交（大写被抹/候选窗闪组合/英文结尾组合挂起）——
  根因=SendInput VK_PACKET 事件流经自家 IME、英文字母恰是拼音键位。修=
  `_send_text` 注入后 **2s 排水窗**内 VK_PACKET 直通不进组合（键过滤与注入
  分属两线程、尾部事件晚于 SendInput 返回 ~260ms 落地，注完即清不够）；真键
  永非 VK_PACKET 零影响。状态 UI 当日两轮迭代：候选窗字符画版（🎙+块字符
  音量条）被否「敷衍」→ **独立自绘黑色悬浮胶囊** `_VoiceCapsule`（底部居中
  距底 80、**配色黑色系=主人偏好不取绿色**；话筒钮形状画不赌 emoji 字体、
  呼吸圈+波形条 GDI+ AA、点击=录音中停止，Linux 同款；GDI+ 不可用退化
  候选窗文字浮标）。`level` 随 voice_poll 下发 0..1 归一（server 共享源码
  **待 Linux 合并轮吸收 voice.rs/protocol.rs**；addon 不读此键零影响）、
  轮询 900→300ms、voice done 日志字数化（A25 口径贯彻 python 侧）。顺手修
  ctypes 两雷：DefWindowProcW/SetWindowPos 缺 argtypes 时 64 位消息参数
  溢出（裸 `-1` 零扩展→ERROR_INVALID_WINDOW_HANDLE，32 位 pythonw 恰好
  无事）；GDI+ 平板 API 导出名 GdipClosePathFigure/GdipCreatePen1（常见
  记法 GdipCloseFigure/GdipCreatePen 不存在）。三态截图验收过、test_logic
  全过（语音断言迁胶囊桩）、cargo 202 不变。
- **2026-12-21 胶囊二轮收敛（A27 续，主人实机反馈）**：①**透明化**——胶囊
  外圈方形亮框=DWM 圆角偏好沿**窗口矩形**画的 Win11 边框，关
  （DWMWCP_DONOTROUND）后纯 region 裁形、四角全透明；②录音条再缩短（去
  「本地/云端」标签、计时只显示已讲、波形区 110→80）；③**整理卡纯文字化**——
  处理态从话筒+底部小字改为纯文字卡（小字「识别中…」+转写 14px 大字折行
  ≤3 行、宽高按 DT_CALCRECT 实测自适应、12px 圆角卡），主人定案「全部
  文字显示+文字放大」；④**「上屏后框不消失」真凶修复**——`_voice_stop`
  曾无条件把「… 识别中」写进候选窗（胶囊在役时本不该走回退），该候选窗
  无人收尾一直挂在光标边；修=回退仅胶囊缺席才走（`_voice_cand_shown`
  旗标）+`_voice_end` 两窗都收；⑤voice done 日志补 `llm=N` 标记（主人
  问「有没有大模型整理」——server.log 每会话有「整理 XXXXms」实证在跑，
  cloud-llm.conf 三级兜底）。test_logic 全过、截图复验过。
- **2026-12-21 胶囊复核收敛（A27 续，主人实机反馈三修）**：①**小型化**——
  高 64→46 逻辑px、话筒钮 44→34、波形区 170→110、字体 16/12→14/11
  （初版「太大」）；②**稳定化**——初版每次 300ms 轮询都重设 region/位置
  + 直接画屏 DC 逐形状上屏=肉眼闪烁（「一直闪烁/不稳定」两根源）：修=
  布局按（状态+文本）键门控、region/位置按尺寸变化才重设、显示器工作区
  按会话冻结（中途前台变化不拖动胶囊）、内存 DC 整帧 BitBlt；③**结束即
  收窗**——上屏完成后不再挂 ✓ 提示（上屏文本本身即确认；✗ 错误 2s 自收）
  （「输入框不应残留」）。记录纪律：主人点名**不在文档/记忆里写参考了
  其他输入法**——设计一律按主人需求表述（12-21 已全量清理）。
  test_logic 全过、复验截图过。
- **2026-12-21 整理链纯云端化（主人拍板，本机 cloud-llm.conf 热生效）**：
  云端超时 6s→10s（MiMo/DeepSeek 各 10s，主人判定 6s 偏短）；**撤本地
  1.7B 整理退路**（2026-11-04 实测整理质量不合格，1.7B 正职仍=A9 逐键
  重排）；断网场景无需整理——两云失败自动上屏 ASR 原文；**本地整理默认
  关闭**，其他电脑需要时链尾自行加回 [本地退路] 节（配置文件内备注有
  恢复样例）。1.7B 常驻 :8080 不动（重排唯一消费方）。
- **2026-12-21 设置入口收敛·上（托盘试验轮 + 编辑器迁 conf）**：①**编辑器
  换编辑目标**——桌面快捷方式改名「灵犀云端模型配置」，编辑目标从 llm.json
  （11-06 起退役、改动不生效的旧账）迁 `%LOCALAPPDATA%\lingxi\cloud-llm.conf`
  （服务端每次调用现读的真链路文件）：网格行序=兜底链顺序、地址=完整请求
  路径、超时空=服务端默认、extra=单行 JSON（非法 JSON 拒绝写盘）；保存即
  生效；头注释由编辑器统一重写（手写注释不保留，样板内含 [本地退路] 恢复
  样例）；.bak 备份 + 外部修改守卫 + 三自检开关全过；本地大模型组改纯
  进程开关（状态/health 双探 + 开/关，不再摆可编辑假字段）。②**托盘试验**
  （pipe_server 常驻进程挂 Shell_NotifyIconW 托盘，左/右键→设置；Win11
  NotifyIconSettings 按 pythonw 后缀匹配写 IsPromotable=1——GUID 形式路径
  剥前缀、KEY_READ 句柄须重开 KEY_SET_VALUE 两坑已踩平；整线 try/except
  失败隔离）。**事后纠正：此轮把任务栏「灵」图标误当托盘验证成功——实为
  语言栏 windows-mode-icon 模式图标（语言栏条目，非托盘）**；托盘实际收在
  「^」折叠区。Why：主人问「其他电脑安装会不会出现设置界面」（此前不会
  ——工具是独立手装脚本）+ 点名任务栏右键直达；系统不开放输入指示器
  （中/英切换器）右键给第三方 IME，输入法自己的右键面=语言栏条目（下条）。
- **2026-12-21 设置入口收敛·下（语言栏模式图标右键菜单，正解落地）**：
  主人贴微软拼音「右键中/英图标→全半角/设置菜单」点名同款。实现=模块层
  三钩子接 PIME 框架现成链路，**零 C++ 改动**：windows-mode-icon 按钮
  tooltip 改「灵犀拼音（右键：设置）」；`onMenu("windows-mode-icon")` 返回
  菜单 `[{"id":1,"text":"配置"}]`（初版「云端模型配置…」，12-21 主人令改
  短名「配置」）（PIMELangBarButton::OnClick 对
  windows-mode-icon+右键有特判：onMenu RPC 拿菜单→TrackPopupMenu→
  onCommand(id, COMMAND_MENU)）；`onCommand(1, 菜单|左键)`→`_open_settings()`
  （左键=直达设置，commandId=1 与菜单项 id 双关同一入口；编辑器缺装退开
  conf 原文）。W2 手写 TIP 的 tsf_langbar.h/LingxiModeItem 是已注销死代码
  （转 PIME 决策时退役，勿当现役链路）。托盘去留待主人实机确认右键菜单
  后定（保留作折叠区后备入口）。
- **2026-12-21 右键菜单验收通过 + 三入口收敛为一（主人令）**：右键「中/英」
  →设置菜单实机验收好用。①**撤桌面快捷方式**（装机脚本同步去掉建 lnk
  步骤，只装编辑器本体）；②**撤左键直达设置**（与右键重复、易误点）——
  addButton 不再带 commandId，onCommand 只认 COMMAND_MENU，左键成纯无
  动作；③**撤托盘**（pipe_server 整块 Shell_NotifyIconW 移除——语言栏菜单
  验收后双入口冗余，IsPromotable 两坑记录随代码作废）。现役唯一常驻设置
  入口=中/英图标右键菜单（编辑器缺装退开 conf 原文）。
- **2026-12-21 图标 DPI 定案（主人问多屏/分辨率一致性）**：任务栏请求物理
  像素=32 逻辑×系统 DPI；帧位补全 16/24/32/40/48/64/80/96/128（gen-icon.ps1，
  此前仅到 64 → 本机 3200×2000@250% 请求 80px 会被 1.25x 放大发虚）；
  LoadImage 按请求值精确命中帧=1:1 不重采样。同 DPI 多屏逐像素一致；**混
  DPI 多屏=系统按单份 HICON 缩放**（语言栏条目无 per-monitor 图标接口，
  输入法侧不可控，微软拼音同此），软化程度∝DPI 比值。
- **2026-12-21 右键菜单宽度定案不改（主人拍板 A）**：菜单只有「配置」两个
  字时框显空旷——实测裸 CreatePopupMenu+同款条目弹出几何逐像素一致，宽度
  =Win32 系统菜单固定内边距（左勾选槽+两侧留白 ~58 逻辑px），文本越短占比
  越大；SetMenuInfo/MNS_* 无收窄口子，紧贴文字须走 owner-draw（libIME2
  打补丁+重建 DLL+提权部署），外观优化不划算。勿再提。
- **2026-12-21 配置编辑器两页化定案（主人方案+AI 三条修正）**：标题改
  「灵犀输入法配置」，TabControl 两页——页1 大模型按功能指派：① 逐键级
  重排=本地 1.7B 固定不设模型选择（2026-11-22 实测逐键级仅本地可行，
  250ms 超时约束下云端/NPU 均不达标，开云端候选=每键白等+熔断）；② 识别
  =whisper 模型选择（models 目录 *.bin 清单，写 voice.json + 自动重启
  whisper-server；ASR 协议不同，不并入 chat 模型清单；ime_lingxi 同步改
  env > voice.json > 默认三级解析，重启/换机选择不回退）；③ 整理=云端
  首选指派，落盘=选中节排 cloud-llm.conf 链首、其余按原序自动兜底
  （server 零改动保存即生效）。页2 已配置模型=本地两族（llama.cpp :8080 /
  whisper :9081，状态+开关）+ 云端兜底链网格（改动即存/.bak/外部守卫照旧）。
  顺手修旧版真坑：LoadedMtime 未初始化→首次编辑自动保存必走异常分支不落盘。
- **2026-12-21 配置编辑器二轮定案（主人实机反馈三调整 → 清单/使用分离）**：
  ①②③ 上轮方案实机验收不过：页2 云端组没显示（**真因=grpCloud 漏挂
  tabRes，一行修复**）、识别改不了模型、整理是"自动全量兜底"而主人要
  「配多个只勾用一两个」。重构为**清单/使用分离**：新增编辑器私有清单
  `cloud-models.conf`（全部云端平台 + 类型列 整理|识别，server 不读）；
  页1②③ 改勾选+排序列表（列表序=链序），保存时生成两条服务链（整理序→
  cloud-llm.conf、识别序→cloud-asr.conf），未勾选留清单不进链，首启自动
  迁移（原两链全节按类型收入、勾选态=原链，实测节内容与迁移前逐字段
  一致）。识别板块=本地 whisper（*.bin 下拉 + 「浏览…」任意 ggml）+
  云端识别链勾选排序；整理=勾选排序（严格子集，「首选=链首」语义保留）。
  守卫分层：清单照旧外部守卫；两条链=生成物，外部改过→跳过重生成+提示
  （重开编辑器收编）。Why：server 只认两条链文件，清单放不放链外平台决定
  「配置多个、使用子集」能不能表达；类型列解决 ASR/chat 协议不同源（同名
  MiMo 两行=整理 chat + 识别 ASR，类型域内查名无碰撞）。
- **2026-12-21 配置编辑器三轮定案（主人实机四反馈）**：① ▲▼ 调序真 bug=
  同步重建列表后 SelectedIndex 归 -1，连点第二次失效——加 KeepSel 按名回选
  修复，按钮 ⬆⬇ 改 ▲▼（YaHei 字形稳定）；② 页签「已配置模型」→「模型
  配置」（主人令）；③ 云端清单改**按平台一行**（主人定案：一平台可同时有
  整理与识别模型）——地址/key/extra 共用，整理模型/整理超时、识别模型/
  识别超时按角色分列，取代二轮"类型列分行"（同名平台两行的别扭随之消失）；
  生成两链时各取其角色列，extra 不进识别链（仅整理请求体）；旧格式清单
  自动从两链重建+同名合并（实测 MiMo 一行带双角色、两链值逐字段与迁移前
  一致，仅 key 行序被生成器规整）；④ 文字模糊+布局裁切根因两条：WinForms
  进程未声明 DPI 感知（250%→本机实为 200% 屏被系统位图拉伸发糊）+ **.NET
  Framework 的 AutoScaleMode.Dpi 缩放不完整**（窗体放大而子控件停在设计
  坐标，字大框小全面裁切；补 AutoScaleDimensions 也只修一半）。终案=
  SetProcessDPIAware + **AutoScaleMode.None + 控件就位后按
  GetDpiForSystem/96 一次 form.Scale()**（确定性，不依赖自动缩放语义）；
  AutoSize 控件按原生字体测宽 > 设计值×倍率，右缘按钮须留双倍余量、纵向
  行距放宽（截图逐轮验证：开窗→截 PNG→目检，改坐标盲调必翻车）。混 DPI
  副屏仍系统缩放，同语言栏图标定案。**坑：python 脚本改含 BOM 的 ps1 须
  保单层 BOM（utf-8-sig 重写会在已有 BOM 上再叠一层 → PS 解析崩、param
  失效直落 ShowDialog 挂窗）**。
- **2026-12-21 配置编辑器四轮定案（主人令「Win11 原生界面」→ WPF 重写）**：
  视图层 WinForms→WPF（逻辑层零变化）：设备无关像素布局、DPI 由系统处理
  （终结三轮裁切史）、深色卡片风（主人黑色系拍板；卡片=圆角 6px #2b2b2b、
  accent 下划线页签）、DWMWA_USE_IMMERSIVE_DARK_MODE 深色标题栏（19/20
  两发）、窗口可拉伸、字体 Segoe UI Variable+YaHei 回退；测试钩子
  LINGXI_CONFIG_TAB=2 直开「模型配置」页（截图目检用）。**P0 污染事故与
  修复**：AutoSaveTest 的 `$win.Close()` 会触发 WPF Closing→Save-All，彼时
  探针路径已还原为真路径而内存还是探针状态→探针数据写进真清单/两链（真
  配置一度只剩 DeepSeek+probe-model）。恢复=会话内存留档的真实值手写两链
  +删清单让迁移重建（字节级核验：真实 key/模型齐、probe 零残留）；修复=
  Closing 挂接包 `if (-not $AutoSaveTest)`。教训入档：**无头测试一律不得
  挂「退出时保存」类钩子；探针重定向+内存态双轨并存是污染温床**。XAML 坑：
  画刷键与样式键不可重名（Sub/Card 双撞→ResourceDictionary 拒收）。
  同日补笔：标题栏左上角+任务栏图标=「灵」icon.ico（与输入法任务栏按钮
  同源；主人令换掉 PowerShell 默认图标），编辑器目录自带副本、安装脚本
  随拷、缺文件不碍启动。任务栏这枚有两层坑，缺一仍显示 PowerShell 默认
  图标：① WPF Window.Icon 只通标题栏小图，ICON_BIG 在 powershell 宿主
  下落空→句柄建好后 SendMessage 补发大图+类图标；② Win11「合并任务栏按钮」把 powershell 宿主窗口归进
  powershell.exe 组、组按钮永远用 exe 图标→进程级设显式 AppUserModelID
  （Lingxi.ConfigEditor，须在首窗显示前），任务栏才给独立按钮。两坑由
  主人实机指认+DPI 感知截屏逐层取证（托盘「灵」是输入法自身按钮，勿混）。
  同日二补：图标弃文字白描（白细笔画透明底在深色任务栏发糊，主人指认）
  改深色圆角卡片+灵字 Bold+页签同款 accent 蓝条——gen-config-icon.ps1
  单张 1024 母图一次绘成、HighQualityBicubic 缩帧（逐尺寸文字栅格化是
  旧糊根因）。又修「点击出不来界面」：一度误判前台锁，真根因=**位长**——
  管道服务是 Program Files (x86) 的 32 位 python，它拼的 System32\
  powershell 被 WOW64 重定向成 32 位 PS，而图标钩子的 SetClassLongPtrW
  是 64 位专属导出→SourceInitialized 抛 EntryPointNotFound 中断
  ShowDialog、窗口连闪都没闪（旧版无 64 位专属调用故「之前可以」；agent
  全程用 64 位 bash 链复现所以一直复现不出——教训：实机故障必须按真父
  进程位长复现）。双修：编辑器类图标按 IntPtr.Size 分派 SetClassLong
  PtrW/W 双入口（32 位宿主也活，部署 tools 即时生效）；_open_settings
  改 Sysnative 解析优先 64 位 PS（Sysnative 仅 32 位进程视角存在，64 位
  进程自然回落 System32；随输入法下次重启生效）。Topmost 抢前保留（后台
  pythonw 拉起天然难抢前台，置顶一瞬带回前台）。
  同日三补：主人截图指认任务栏图标仍糊——真凶=尺寸槽写反：SHDefExtractIcon
  的 nIconSize **低字=大图、高字=小图**，先前传 16/64 写反，16px 被塞进
  大图槽，任务栏 200% 要 48-64px 只能硬放大→必糊（标题栏拿 64px 缩显，
  故当时看着还行）。弃 SHDefExtractIcon 双槽改 **LoadImage 按
  GetSystemMetrics(SM_CXICON/SM_CXSMICON) 逐槽取帧**，尺寸随 DPI 走
  （200%=64/32，ico 十帧 16-256 正好命中 1:1 零缩放）。教训：补发图标
  的尺寸必须按槽位向系统要，手填常量两头都错。
- **2026-12-21 语音上屏改「编辑窗确认制」（主人提案）**：识别完不再直注入，
  弹可编辑窗 `_VoiceEditor`（全仓首个可聚焦窗；Enter=上屏到**当时**前台，
  页脚实时显示目标窗标题，Esc=取消，途中可改字，注入失败窗保留重试）。
  为何=当日两起丢字事故：旧前台守卫把切窗后的 260 字整段丢弃 + 33 字注入
  进不收键的控制台无声消失（AI_PLAN-WIN §6.6）。旧「前台窗口守卫：切窗
  放弃上屏」随之退役勿恢复；conf「语音编辑窗=0」退回直注入（编辑窗初始化
  失败同样直注入降级）。server/DLL 零改动；Linux 直上屏不变。
- **2026-12-21 语音修复轮（双 agent 全链审查驱动）**：①识别整理中不再吞键、
  单击 Ctrl 不再取消（静音自动停后 processing=说话间隙常态；取消走 Esc）；
  ②编辑窗注入前目标窗校验（陌生窗抢前台→不注入带原文重开）+空文本确认=
  取消+\r\n 归一+「语音多行提交」win 生效；③server：取消会话即时中止不上云、
  WAV 内存直传、尾静音裁剪、幻觉覆盖率判定、口述标点守卫、剥引号成对、
  48k 录音器首块 panic 修复、VAD 武装 150ms、收尸移后台；遗留=胶囊跨线程
  竞态/管道读无超时（ROADMAP #32/#33）。
- **2026-12-22 语音遗留收尾轮（ROADMAP #32/#33，双项全收）**：①**胶囊跨线程
  收尾竞态**=会话终结收口 `_VoiceCapsule.end_session`：终结代 `_epoch` 锁内
  推进 + `HIDE(代)` 入队，杀 timer/收窗归胶囊 UI 线程按队列执行；迟到的
  会话态 SHOW 按快照代在 UI 线程裁决丢弃（与跨线程 PostMessage 入队顺序
  无关），错误卡（终态）不被终结压制——残留「正在听…」无人轮询、错误提示
  一闪即没两形态根除；错误卡自收拆独立 tid=6（tid 规约：4=语音轮询、6=终态
  卡自收——终结杀 4 保 6、新会话开录摘 6，tid=2/3/5 口径不变）；`_voice_poll`
  transact 后补 voice 复查（Esc 后迟到 ready 不再弹编辑窗）。候选窗降级路径
  不套会话代（其 SHOW/HIDE 同时承载打字主流，poll 复查已削主窗口，留观察）；
  编辑窗 tid 独立（1=目标刷新/2=单发延迟）无此竞态面。②**管道读侧 10s
  超时**：`_read_line` 改 PeekNamedPipe 轮询等数据（use_last_error 独立
  实例取真实错误码；等待 1ms 步进 10ms 零额外延迟；EOF 归一 `b""`、None
  专属超窗），超窗按失败 close 重连——lingxi-server 挂死单请求不再经
  `_io_lock` 冻结全部按键/轮询，也不再触发 pipe_server 60s 看门狗硬崩
  python 引擎进程（编辑窗草稿随进程消失=全仓唯一「静默丢弃」面收口；
  看门狗保留兜引擎真死锁，残余面记录于 pipe_server.py 注释）。
  **同日晚 #33 补洞**（首日修复只护业务读，复查发现两个洞）：①重连探测
  `_server_alive` 的 `fd.readline()` 仍无界且持 `_io_lock`——读超时释放后
  的下一次重连必经此处，60s 看门狗照样硬崩：改 `_probe_server` 三态
  （alive/gone/hung），ping 读 1s 有界；②无熔断——半挂死时每键重连再等
  满超时=前台每键冻 ~5-10s 且看门狗永不触发：加进程级熔断 `_Breaker`
  （超窗全实例立即降级，后台每 2s 探测，alive/gone 都放行——gone 必须
  放行否则 server 被杀后熔断永开、server 永不重拉）+ 降级可见（打字
  toast 报原因、语音开录报真因不再误报「未启用」、录音中熔断 >10s 收
  会话报错）；读侧超时 10s→5s（熔断落地后超时只决定首次命中冻结时长，
  误判代价=探测 2s 自恢复）。test_logic 键驱回归 +18=303 全过（插桩对时
  模拟：迟到 poll 拦截/show+arm 间终结续挂空转/终结代裁决单元/tid6 分家/
  开录摘 6；隔离假管道服务：名字带 pid 绝不碰生产管道、SERVER_EXE 指向
  不存在路径绝不 Popen——超时返回/熔断进程级快失败/alive-gone 双路径
  自动恢复/降级呈现；红绿反证：探测读改回无界 readline → t105 精准变红；
  测试基建坑：DisconnectNamedPipe 打在 ConnectNamedPipe 等待中的句柄=
  调用方卡死，假服务 kill 须经 accept 线程收句柄）；e2e_partial 过。
- **2026-12-22 本地 ASR 默认关拍板（主人第二拍板，覆盖 A24「常驻自启」与
  同日 0943211「win prewarm 自启不动」）**：本地 whisper **备而不用、
  默认不自启**——云端识别质量够日用。prewarm 顺带拉起 + HKCU Run 开机
  自启 launcher 一并收进总开关 `voice.json` 的 `local_asr`（缺=关；
  env `LINGXI_VOICE_ASR_SERVER_URL` 显式设置视为手动开启）：关=`_ensure_
  whisper_server` 入口直接返回、`_server_env` 不注入 ASR URL（转写直走
  云端链，零本地试探等待）；开=原行为恢复（HKCU Run 项不动，开机空跑
  一次 launcher 即退）。开关唯一 UI 入口=编辑器页2「本地识别」开关
  （开=写 true+拉起就绪，关=写 false+停服）；切模型（Write-VoiceJson）
  保留开关现值。test_logic +11 例（开关合同：缺文件/model-only/开/URL
  注入/env 尊重/坏 JSON 落关）。
- **2026-12-22 配置编辑器四轮（主人三令）**：页1② 标题精简为「② 语音
  识别 · 云端识别为主，本地 whisper 备用」；卡片内云端识别链挪到本地
  模型前（云端为主叙事）。识别模型改**选择即存**：撤「应用并重启服务」
  按钮——服务运行中自动重启生效，未运行仅写 voice.json 不拉起（修正旧
  按钮未运行也拉起、违背默认关拍板的偏差）；页1 服务未运行时下拉框内
  显示禁用提示「当前本地模型未运行」。页2「本地模型」卡 whisper 行加
  模型下拉（与页1② 同源联动，同一 voice.json）。**流程坑备档**：编辑器
  是拷贝部署（`%LOCALAPPDATA%\lingxi\tools`，install-llm-config-tool.ps1
  负责拷贝，非 PIME 模块那种 junction）——上轮口径改动只落仓库没跑
  install，主人重启后配置页仍旧文案；此后改完编辑器必须部署+抽查副本。
  SelfTest/AutoSaveTest PASS。
- **2026-12-23 配置编辑器五轮（主人实机四反馈）**：①「浏览…」挪页2——
  页1② 只做选择（下拉=models 目录清单），任意 ggml 浏览入口归页2「语音
  识别」行（whisperBrowse，选中即走选择即存路径、两框同步）；② 撤页1②
  asrStatus 状态行（信息与下拉/页2 行重复）；③ 页2 下拉加宽 260→320、
  行状态文本与下拉间距拉开；④ 撤页1② 本地模型行上方的行为说明小字
  （「选择即存…」语义归文档，UI 不再赘述）。SelfTest/AutoSaveTest PASS，
  重新部署。
- **2026-12-23 配置编辑器六轮（主人实机反馈）**：页1① 说明文字精简为
  「逐键级仅支持本地模型，云端模型有延迟不达标。」——撤 2026-11-22 实测
  细节括注（结论保留于历史条目与文档）与「语音整理不走这里」句（页1③
  卡片自明）。AutoSaveTest PASS，重新部署。
- **2026-12-23 配置编辑器七轮（主人实机反馈）**：撤页1③ 语音整理卡片底部
  说明小字「断网无需整理：全部失败自动上屏语音原文（2026-12-21 拍板撤本地
  整理退路）。新平台在「模型配置」页新增（填「整理模型」列）后此处勾入。」
  （UI 精简；机制口径保留于生成的链文件头注释与 USAGE/ARCHITECTURE 正文）。
  SelfTest/AutoSaveTest PASS，重新部署（哈希比对一致）。
- **2026-12-24 语音缺省直投轮（主人拍板四项）**：①**上屏缺省两端反转为
  直投**——编辑窗确认制（12-21 提案、12-22 两端现役）转可选：调试期可查看/
  调整识别内容，功能成熟后日常直投不再弹窗，后期需要再开回。钥匙同一把
  （input.conf「语音编辑窗」）：server 缺省 false（`input_conf::voice_editor`
  兜底同步翻转、parse 坏值回落 false；conf 显式 =1 开回确认制），win 前端
  `_load_voice_editor` 缺省 False + 撤模块级 `VOICE_EDITOR_ON` 改每语音会话
  现读（对齐 `_local_asr_enabled` 现读先例——配置编辑器「保存即生效」），
  直注失败兜底弹窗带原文（无静默丢弃纪律保留），编辑窗在屏互斥与开关值
  解耦（新增 `_VoiceEditor.peek()` 只读探测防草稿覆盖）；E2E 基线段本就显式
  =0，断言零改动。**直投固有取舍留痕**：录音/识别期间切窗文本进切换后的
  前台窗（不丢字但可能进错窗——12-21 弃 260 字守卫的反面），主人拍板接受；
  Linux 直投切窗即取消=旧防错窗守卫随 `editor` 字段自动切换。②**配置编辑器
  三页化**（主人令：原「大模型」页按功能拆分，语音是一个整体功能）——页1
  「逐键重排」、页2「语音」（① 识别 ② 整理 **③ 上屏方式**：单选直接上屏/
  弹编辑窗，点选即写 input.conf「语音编辑窗」，保留 BOM/换行风格/其余行
  原位替换 `Write-VoiceEditorConf`）、页3「模型配置」原样后移；页签引用
  全量改口径；`LINGXI_CONFIG_TAB` 钩子 1/2/3。③**编辑窗自适应重构**——
  12-21 版两根因实证（生产 `_scale=2`：宿主进程 DPI 感知=0 但窗口线程级
  per-monitor v2 生效；折行量测矩形把物理px 再乘 s=行数低估一半 + 210 逻辑px
  高度死上限，191 字会话实测裁字不挂滚动条）：高度改 EDIT 控件自报
  （EM_GETLINECOUNT/EM_POSFROMCHAR），上限=冻结工作区高 70%、超限挂滚动条，
  编辑中 EN_CHANGE 随内容长高/收回（底边锚定、`_layouting` 闸防程序化
  SetWindowText 误触发）。④胶囊 processing 无转写文字=独占态居中
  （14px 主文本色与「正在听…」同级，水平按最宽形预留防动画点抖动；有转写
  时小字头+正文 Linux 同款不动）。cargo 208 全绿 + test_logic 334（+20=
  直投全链路/失败兜底/互斥解耦/loader 合同）+ SelfTest/AutoSaveTest PASS
  （+input.conf 读写回路：BOM/CRLF/别名/同键多行/追加/新建）+ 部署复验。
- **2026-12-24 配置编辑器八轮（主人实机反馈）**：「语音」页① 云端识别链
  列表框高度 100→64（放两项——识别模型 1~2 个够用）；② 整理链列表框保持
  100 三行（现役勾了三个平台，主人明示不缩）。AutoSaveTest PASS，重新部署。
- **2026-12-24 win 模型配置页卡化轮（主人令「取消本地模型，仅保留云端模型；
  界面按 Linux」，附 Linux 端截图）**：①**本地两族卡整撤**——llama.cpp
  状态+「开/关」（12-24 早间轮接回的唯一启停入口）与 whisper 模型下拉+状态+
  开关+「浏览…」任意 ggml 全部退出设置=Linux A31「设置不夺权」同款哲学
  （llama 拉起归 `%USERPROFILE%\models\llama-cpp\start-llama-server.cmd`；
  whisper 模型选择收敛语音页① 下拉一处〔voice.json 同一把钥匙〕、
  `local_asr` 自启标志归脚本/手改；**勿重提**）；连带撤 Get-LlamaRunning/
  Wait-LlamaReady/LlamaDir 死件与页3 whisper 探测块。②**云端网格→平台卡
  列表**——DataGrid 撤除（连 DataGrid 系样式），改 Linux
  `settings/lingxi-settings.py` PlatformRow 同款：每平台一张可折叠卡（子卡
  XAML 每卡独立 Parse 挂进主窗树=隐式深色样式生效），折叠头=名称+「整理 X ·
  识别 Y」副题（未配置角色=「未配置任何角色模型」），卡头五钮=删除/连接检测/
  下移/上移/展开（MDL2 字形，顺序同 Linux 截图），点卡头空白=同展开；
  展开 8 字段=名称/地址〔完整请求路径〕/API KEY〔PasswordBox 圆点遮蔽+眼睛
  MDL2 E7B3 显隐明文〕/整理模型/整理超时/识别模型/识别超时/扩展参数 JSON，
  标签文案与 Linux FIELDS 逐字同源。③**数据层零变化**——仍是 `$Script:Rows`
  行对象 + Save-All 全套（清单 .bak/外部修改守卫/双链生成/Prune-Sel），卡编辑
  框 TextChanged/PasswordChanged 即回写行对象，500ms 去抖落盘（Linux
  debounced_save 同款节奏）；Collect-RegistryFromRows 数据源 grid.Items→
  `$Script:Rows`；事件一律 `$args[0].Tag` 携带本卡引用（PS 脚本块不捕获函数
  局部变量的既有坑）。④卡题「云端模型」→**「模型配置」**（主人令）。「云端
  识别链为空」页脚文案同步去页3 开关提法。⑤探针同步扩：ProbeDlg +页3 本地
  五控件/grid 确已撤断言 + **卡编辑回写核**（播种行→建卡→改字段/KEY/眼睛
  互切断言行对象回写与副题刷新；保存去抖 timer 掐掉=零盘风险）；
  `LINGXI_CONFIG_EXPAND=1` 首卡展开目检钩子（同 LINGXI_CONFIG_TAB 口径）。
  同令追加：**页底「关闭」钮撤除**（WinForms 时代遗留的便利钮=右上角系统 ✕
  等价冗余，Linux 同款亦无；主人 12-24 问询后拍板撤，勿重提）。
  SelfTest/AutoSaveTest/ProbeDlg 全绿 + 截图目检（折叠/展开两态对齐 Linux），
  重新部署。
- **2026-12-24 win 两卡卡化轮（主人令附截图指认太丑：「云端模型上方增加一条
  线，和本地模型上方的线一致」+「云端模型的展示可参考模型配置页」；拍板
  整理卡一起改成同款）**：两卡卡题下加 1px Line（asrCloudSep/llmCloudSep，
  与本地模型上方线同款）；「语音输入整理」卡题去「· 云端」尾、其后加「云端
  模型」标题行+`btnLlmAddModel`（识别/整理同骨架）；云端链撤 lstAsr/lstCleanup
  两 ListBox+右侧文字钮列+两侧候选池下拉与「＋勾入」，改**页3 平台卡同款单行
  卡**（$ChainRowXaml 独立 Parse：题=平台名+灰字副题「识别/整理 模型 · 超时Nms」
  〔Linux ChainList 同款格式〕+行内 ✕移出/▼下移/▲上移 MDL2 图标钮 32×26，
  度量照 $PlatformCardXaml）。数据级：Get-AsrCandidates 泛化 **Get-ChainCandidates**
  双角色（ChainRoles 表=asr/llm 各 model/timeout/label；Linux 侧
  lxconf.chain_candidates 同语义对位件，合并 75740c2 带入）；卡化件 New/
  Rebuild-ChainCards+Update-ChainCardSubtitle+Move/Remove/Join-ChainRow+
  New-ChainCandidateMenu（只建不开=探针直测项数）。**实锤坑（AutoSaveTest
  卡片行点击组抓住）**：勾选序 ArrayList 的变更操作必须**直写 $Script:SelAsr/
  SelLlm**（成员访问/传参）——赋值中转（`$sel = if …`）被 PS 对右侧 IEnumerable
  展平成快照数组、函数 `return ,$list` 一层包装也挡不住输出流递归展平，引用
  丢失 Remove/Move 全落空；已在 ChainRoles 段注入档。随撤：KeepSel 按名回选、
  ComboSyncing、New-ChainItem/New-PoolItem/Get-SelTag/Get-ItemIndexByTag、
  Join-AsrPlatform、旧九钮处理器（勿重提）。探针：SelfTest 候选组双角色化
  （C 行带双角色模型=两侧唯一候选）；AutoSaveTest +③b 卡片行真点击路径
  （RaiseEvent ▲▼✕/候选菜单项，断言勾选序/链文件/卡片三方同步+越界不动）；
  ProbeDlg +两容器/两钮/两分隔线在位+旧控件十五撤断言+卡片数=勾选数/副题
  「{角色} {模型}」起头/三钮 Tag 齐/菜单项数=候选数。验证=pwsh+PS5.1（64/32
  位真宿主）三探针全绿；PrintWindow 目检（真数据单行卡+沙箱多行卡堆叠/长名
  TextTrimming/三钮右贴）；install-llm-config-tool.ps1 重部署 SHA256 一致。
  合并背景：本轮开工时 origin/master 前进两提交（75740c2 组头两钮轮/cd48599
  本地组折叠轮=Linux 侧同题令实现），照 12-24 变体流程 merge 进 win-main
  （198be11；FEATURES 配置界面行冲突=Linux 列取新版+win 列取 HEAD 完整版）。
  两端增加模型交互形态各自拍板并存：Linux=ChainAddDialog 勾选弹窗、win=候选
  菜单（主人分别拍板；如需统一待主人示下）。
- **2026-12-24 win 语音卡重构轮（主人令四点：删「本地识别暂不可用…」句/
  本地模型按端口自行检测+移至端口下方+未运行默认折叠/卡题「语音识别·云端
  识别为主，本地whisper备用」→「语音识别」+下方加「云端模型」标题与「本地
  模型」同级/云端模型默认 MiMo Coding Plan+增加模型钮放标题行最右）**：
  两拍板——①本地模型行=**只读自动检测**（旧下拉与「选择即存→重启
  whisper」撤除，切模型回归手改 voice.json）；②增加模型钮=**弹候选菜单**
  （候选池下拉与「＋勾入」撤除）。落地：卡题→「语音识别」；云端组标题行
  Grid（「云端模型」14px SemiBold +「＋ 增加模型」钮右贴），钮点击=
  ContextMenu 列 `Get-AsrCandidates`（清单中带识别模型、未勾入=原候选池
  同口径，数据级函数放 Prune-Sel 后=SelfTest 可直测）点选 `Join-AsrPlatform`
  勾入链（SelAsr 纯平台名机制零变化；行=「平台 · 模型」Tag=平台名不变），
  空候选=禁用项「无可增加——先在「模型配置」页为平台填「识别模型」」；
  列表 ▲▼/✕移出保留（移出挪右侧按钮列与 ▲▼ 同栏）；「云端识别链 = …」
  状态行保留。**默认模型=链文件现势**（MiMo Coding Plan 已在链首=显示为
  默认首项），代码不写死平台名。本地组：asrLocalTitle=折叠头（▾/▸ 前缀+
  Cursor Hand+ToolTip，Add_MouseLeftButtonUp 开合）；`$Script:AsrLocalOpen/
  AsrLocalStateKey` 状态机=run/stop/bad 翻转时重置手动开合应用缺省（运行中
  展开、未运行/地址无效折叠），同一运行态内 5s 定时不覆盖手动选择；
  asrLocalRows 容器（地址→本地模型→PID→超时+底注）随开合 Visible/Collapsed；
  本地模型行 asrLocalModel 只读（`Get-WhisperStatus` 扩 model=按端口对号
  进程命令行 -m/--model 捕获〔引号路径优先〕；运行中无本机进程=「无法自检
  （非本机进程）」、本机进程无 -m=「无法自检」；未运行显 voice.json 现值=
  下次拉起生效）；「本地识别暂不可用…」副句连 asrLocalDetail 控件撤除
  （地址无效信息并进标题行红字）。**whisper 拉起族整撤**（Get-WhisperRunning/
  Wait-WhisperReady/Stop/Start-WhisperServer + WhisperExe/WhisperLog 变量 +
  Resolve-ModelItem + Sync-WhisperCombos + Apply-WhisperModel +
  SelectionChanged=编辑器从此零 whisper 进程控制，拉起/自启归 voice.json
  local_asr+脚本/IME，勿重提；Write-VoiceJson 保留=探针/手改口径）。
  Sync-CloudUi 去识别侧池段（整理池原样）；Combo-SelectedItem 随撤。
  探针：SelfTest +增加模型候选组（候选空→探针数组加 C 后唯一候选）；
  ProbeDlg 语音段重写=卡题「语音识别」+增加模型钮在位+poolAsr/btnAsrAdd/
  asrLocalDetail/asrCombo 四撤断言+asrLocalModel 只读+折叠联动（运行中=
  Visible/未运行=Collapsed）+开合状态机（手动翻转 Update 不回摆、箭头随
  开合）；PASS 文案同步。验证=pwsh 三探针全绿+PS5.1 ProbeDlg 过+语音页
  PrintWindow 目检（卡题/云端标题+增加模型钮/MiMo·mimo-v2.5-asr 行/
  本地「▸ :9081 · 未运行」默认折叠）+install-llm-config-tool.ps1 重新部署
  SHA256 一致。失误自纠：XAML 首版把「✕ 移出」随候选池误删（AutoSaveTest
  FindName null 抓住）→挪右侧按钮列恢复。
- **2026-12-24 win 语音页本地端点轮（主人令「设置-语音／语音识别-本地模型
  参考 逐键重排设置，显示状态和本地端点，本地端点按逐键重排逻辑设置」）**：
  同步背景=win-main 11 提交未吸收而 master 先行完成同题 Linux 侧对齐轮
  7db8170（本地组七行+「语音本地端点」修为转写臂每轮现读+新 conf 键
  「语音本地超时毫秒」），主人令「同步下仓库，然后开工」——本地合并
  origin/master（cef29e4；冲突仅两处文档：FEATURES 配置界面行两列各取所长、
  docs/README 快照两序追加+基线取 217 实测版；编辑器 master 未碰零冲突），
  win 侧在其上做编辑器形态：语音识别卡云端行下加分隔线+**状态行**
  「本地模型 :9081 · 运行中/未运行」（红绿，页1 同一 5s 定时探测旁挂
  Update-AsrLocalStatus）+副行（未运行=「本地识别暂不可用（转写走云端识别
  链），云端链不受影响」）+**地址（含端口）/超时（毫秒）**可编辑+
  **PID（自动识别）**只读。写 input.conf「语音本地端点/语音本地超时毫秒」
  600ms 去抖，**两键各自与 conf 现值不同才落键**（免得只改地址冒超时键、
  反之亦然=Linux _write_local_asr 同纪律）；端点 conf 无值框显缺省不回写、
  清空=写空值=回落缺省（隔离实例实证）；超时 0=显式服务端默认 25000 档、
  无效输入回弹上一值（Linux SpinRow 同语义，0-120000）；**server 转写臂每轮
  现读=保存即生效不须重启**——原计划的「保存后自动重启 lingxi-server」随
  master 热读修复整个不需要（拍板② 的重编部署照做、自动重启半砍掉）。PID
  四态文案=本机 whisper-server（CIM 命令行 --port 对号；无 --port=whisper.cpp
  缺省 8080 对不上号=宁空勿错，Linux whisper_status 同款）/ 无本机进程而端口
  在听=监听者名·疑似隧道远端 / 监听进程未知 / 未运行（pid_status_text 四态
  同款）。**下拉旧「当前本地模型未运行（已配置 …）」提示项撤除**（Sync-
  WhisperCombos 去 -NotRunningHint 分支）：未运行由状态行表达、已配置模型由
  选中项直接显示（12-22 未运行提示令+12-24 模型可见令两全，形态换页1 同款；
  选择即存行为不变）。**Read/Write-VoiceEditorConf 泛化**为 Read/Write-
  InputKey（input.conf 单键读写：首个非空值生效=server scan_local_asr 口径、
  -LastWins=后行覆盖口径、别名原位替换收敛中文键、BOM/CRLF/其余行保留、
  缺文件建新带头；VoiceEditor 委托同件且 SelfTest 旧断言全绿=等价证明，
  单一实现防漂移）。探针：SelfTest +input.conf 单键读写组、ProbeDlg +语音页
  本地状态/端点组（控件在位/PID 只读/端点框非空/超时数字/状态行三态/选中项
  非提示项）、AutoSaveTest 不动；pwsh 三探针全绿 + PS5.1 ProbeDlg 双宿主过。
  验证：cargo test win-gnu 实测 200 全绿（core 77+M1 1+server lib 117+bin 4+
  ipc 1；A32 同族撤除 -8 与 Linux 225→217 同构，速查 208「待 win 侧核对」
  注记就此校准）+ release 构建 + 隔离实例实证 conf>env（conf 端点=19081 压过
  env 29081 进启动日志、conf 空值回落 29081）+ 部署件 SHA256 与构建件一致 +
  语音页 LINGXI_CONFIG_TAB=2 PrintWindow 目检（分隔线/状态行/地址/PID/超时
  三行版式对齐页1）。部署：server 照定式（备份 .bak-20261224-voice→taskkill
  →拷贝→restart-ime；在役中断一次=拍板② 承诺范围；热读落地后今后改端点
  零中断）+ 编辑器重新拷贝部署。
