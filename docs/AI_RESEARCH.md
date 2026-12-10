# AI×输入法调研登记（AI_RESEARCH，三轮合并）

> 定位：项目全部调研的登记处。第一轮文献打底在 [AI_PLAN.md](AI_PLAN.md) §7；
> 本文件 = **S 节**（第二轮全网重扫 + U1–U7 提案，原 AI_SURVEY-2026-11.md）+
> **T 节**（第三轮趋势全景 + N1–N11 提案池，原 AI_TRENDS-2026-11.md），
> 2026-11-22 文档精简轮并入；外部引用记作 `S§n` / `T§n`。
> 提案与功能的**状态**一律看 [FEATURES.md](FEATURES.md) §2/§3——本文只放
> 调研正文、证据与参考文献，只登记方向、不动代码。
> 注（2026-11-29）：文中 enhance/memory/续写等落点已随 A13/A14 撤除
> （FEATURES §4）——提案实施时以现役架构为准（[AI_PLAN.md](AI_PLAN.md) §3.4）。

## S. 第二轮：全网调研增补与两侧路线统一提案（2026-11-04，win 侧重扫）

> 定位：AI_PLAN.md §7 参考文献的**增补调研**——第一轮在 Linux 侧完成
> （产出即 §7 现有清单及 §4 各阶段引用）。本轮在 Windows 侧全网重扫，目标三件：
> ① 核对第一轮结论是否过时；② 收录新增项目/论文；③ 给出两侧路线统一提案（U1–U7），
> 供主人在 Linux 侧审阅拍板。本文只定方向，不动代码；执行另开任务。

### S1. 一句话结论

第一轮的三个核心判断（HuoziIME 架构同构性最高、GeneInput 生成式范式、小模型+蒸馏路线）
本轮全部得到加强、无一被推翻。真正的增量五条：

1. **HuoziIME 代码已开源**——AI_PLAN.md §3.2 记的"权重未公开（仅 APK）"已过时，可做实现级对标；
2. **lime 生态**——第一轮只收录了其衍生品 llm-ime，母项目 lime（911★）更成熟且自带 bench；
3. **Windows TSF 参考代码三件套** + fcitx5-windows 移植自述 "currently not working"
   ——社区实证"Linux 引擎直移 Windows"未走通，反证 W2 转 PIME 托管的决策；
4. **语音线增量**：拼音引导 ASR 纠错（Interspeech 2025）可直接挂到 whisper→llama 整理链路；
5. HuoziIME 论文级实现细节（RadixTree KV 复用 / GRPO 记忆触发器 / MCP 跨应用上下文）
   补全出两个可动手项（本文 U2/U3）。

### S2. 增量明细

#### S2.1 HuoziIME 状态更新（AI_PLAN.md §3.2 "持续关注"项兑现）

[论文](https://arxiv.org/html/2604.14159v1) | [GitHub](https://github.com/Shan-HIT/HuoziIME)

- 仓库现状：核心代码已公开，GPL-3.0，v1.0.0-beta（ACL 2026 Demo Track）→v1.0.1-beta，
  17★ 活跃维护；**仅 Android**（YuyanIme + YuyanSDK 子模块 + 二开 llama.cpp）；
  GRPO 训练产物权重仍未单独发布（Qwen3-0.6B 底座公开）。
- **无 Windows 版**——端侧生成式 IME 的 Windows 桌面位仍是空的，灵犀占位。
- 论文实现细节（第一轮未展开，两侧通用）：
  - 三级记忆：L1 KV 缓存（24MB 上限）/ L2 明文事实 + HNSW 向量检索 / L3 参数化（持续微调）；
  - **GRPO 记忆触发器**：先四分类（直接补全/检索/抽取/拒绝）决定本句要不要动用记忆，
    触发成功率 99.7%——灵犀 P2 现在每次 enhance 都注入 few-shot，加触发器省 token 且降噪；
  - **RadixTree KV 复用 + KV-Splice**：冷启动 TTFC 800→1700ms，交互中感知延迟≈0
    ——Windows 核显 Vulkan 路径 TTFC 敏感，直接参考；
  - MCP 协议跨应用上下文同步（不可用则优雅降级）——对照 P0a 会话内 50 字上文，
    跨应用上下文是下一档，server 协议留有改动位。
- License 注意：GPL-3.0 + 零依赖红线 → **只借鉴思路，代码不搬**。

#### S2.2 lime 生态（母项目本体补录）

| 项目 | 一句话 | 对灵犀 |
|---|---|---|
| [lime](https://github.com/xushengfeng/lime)（911★，GPL-3.0，活跃） | Rime Lua 前端 + Node AI 服务器（HTTP `/candidates` `/commit`，HiAE 加密），Qwen3-0.6B GGUF | 架构同构（薄前端 + 进程外 LLM 服务器）；**`dict-llm-v1`（词库草稿→LLM 重排）正是 P1 第二步的同族方案**；自带 bench（速度/延迟/准确率）；双拼/模糊音全支持（ROADMAP #12 可参考） |
| [Deali-Axy/llm-ime](https://github.com/Deali-Axy/llm-ime) | 受 lime 启发，本地 GGUF 做候选重排 | AI_PLAN §7 已收录（衍生品） |
| [FuJiK0/rime-llm-reranker](https://github.com/FuJiK0/rime-llm-reranker) | 鼠须管（macOS）候选 LLM 实时重排（oMLX，同步直连） | 重排交互形态参考 |
| [amzxyz/rime-wanxiang](https://github.com/amzxyz/rime-wanxiang) | AI + 海量语料调优立体词库，主打整句"语句流" | 词库数据源候选（Rime dict.yaml 同格式，两侧可共用） |
| [metasequoiaime/chinese-ime-lm](https://github.com/metasequoiaime/chinese-ime-lm) | 中文 IME 语料/统计/神经模型 + 评测集 | P3 蒸馏语料与评测备选 |

- 差异化定位：lime **无用户数据持久化**（重启丢记忆）——灵犀 P2/P3 记忆蒸馏是独有优势；
  lime 在 Windows 上的前端组合即 Weasel——理论可跑但不必迁移，PIME 路线已通，对照价值为主。

#### S2.3 论文增量

- **拼音引导 ASR 纠错**（[Interspeech 2025](https://www.isca-archive.org/interspeech_2025/zhengjie25_interspeech.pdf)）：
  以拼音约束引导 LLM 纠 ASR 同音错——灵犀语音线（whisper→llama 整理）的现成增强方向：
  先 prompt 约束级（零接口改动）；深做需 whisper-server（:9081）扩 n-best 输出；
- [AttnInput](https://openreview.net/forum?id=9OxTqscUwi)（OpenReview）：RWKV 线性注意力拼音 IME
  ——P3 蒸馏备选架构记录，不改变现行 Qwen LoRA 路线；
- [LLM-Powered IME](https://www.tdcommons.org/dpubs_series/11563)（TDCommons 2026，Google 技术披露）：
  LLM 进 IME 解码/预测路径的工业方案，趋势佐证；
- HCI 侧（W4+ 交互/语音设计参考）：[Rambler](https://arxiv.org/html/2502.05612v1)（CHI 2025，
  语音为主文本输入 diary study）、[Should We Type or Talk](https://arxiv.org/abs/2608.03970)
  （CHI 2026，语音 vs 键盘扰动）、[WSTypist](https://arxiv.org/html/2602.06489v1)
  （CHI 2026，RL 模拟建议采纳行为）、[KeySense](https://arxiv.org/abs/2602.12432)（CHI 2026）。

#### S2.4 Windows TSF 参考代码（W4 正式化/兜底；PIME 已通，不动底座）

| 项目 | 价值 |
|---|---|
| [osfans/PRIME](https://github.com/osfans/PRIME) | TSF 输入法框架 + **LibIME**（C++ TSF 封装），社区公认好上手的 TSF 底座 |
| [chewing/windows-chewing-tsf](https://github.com/chewing/windows-chewing-tsf) | 完整 TSF 文本服务实现（chewing_tip + tsfreg 注册工具） |
| [nathancorvussolis/tsf-sample-ime](https://github.com/nathancorvussolis/tsf-sample-ime) | MS 经典样例的现代可用版（兼容 Windows Store app） |
| [fcitx-contrib/fcitx5-windows](https://github.com/fcitx-contrib/fcitx5-windows) | fcitx5 官方 Windows 移植尝试，自述 **"currently not working"**——社区实证 Linux 引擎直移 Windows 未走通，反证 [WINDOWS.md](WINDOWS.md) §6.1 转 PIME 的决策 |

### S3. 两侧路线统一提案（U1–U7，待拍板）

现状对齐：Linux 里程碑 0–8 完成（P3 蒸馏待数据积累）；Windows W3 两批完成（P2 记忆 +
整句增强接线、语音端到端），**F9 语音编辑未做**。协议/词库/记忆格式两侧已天然同一，
提案聚焦"接下来的活儿哪些是同一件事"：

| # | 提案 | 落点（改哪层） | 归属 | 建议优先级 | 依赖/风险 |
|---|---|---|---|---|---|
| U1 | P1 第二步片段级重排，对照 lime `dict-llm-v1`（词库草稿→LLM 重排）设计对齐算法 | server（enhance/protocol），前端零改动 | 共享 | 高 | 对齐算法难度同前；空格首选不变量守住 |
| U7 | Windows F9 语音编辑补齐（对齐 Linux P4 第二批） | win/pime 模块 | Windows | 高（补齐对齐） | 方案现成（AI_PLAN.md P4 第二批同款）；`deleteSurroundingText` 在 PIME 模块内的可用性待核 |
| U2 | 记忆触发器（参照 HuoziIME：先判断本句要不要注入 few-shot） | server（memory/enhance） | 共享 | 中 | 观察期数据（few_shot_hits/queries 已埋点）支撑收益后再做 |
| U3 | LLM 冷启动/TTFC 优化（RadixTree KV 思路，扩展 prompt cache 播种） | 部署层（llama-server 参数/启动脚本），不改协议 | 各自部署 | 中 | llama.cpp 能力边界；Windows 核显路径 TTFC 敏感、收益最大 |
| U4 | 语音拼音引导纠错：~~prompt 约束级~~（2026-11-05 4B 实测**否决**——读音与错字自洽零信息量，设计稿在 git 历史）→ n-best 路线待排期 | server（voice.rs，两侧同源） | 共享 | 低（搁置） | n-best 需扩 ：9081 接口 |
| U5 | 容错解码 FK2C（GeneInput：不假设拼音正确的按键序列→文字） | core 引擎 | 共享 | 低（P3 后） | 与词库不变量/ROADMAP #8/#9 的冲突面需先评估 |
| U6 | 词库升级评估：万象拼音 A/B 替换/补充 rime-ice cn_dicts | data/（两侧同源） | 共享 | 低 | M1 12 用例 + E2E 不回归是验收线 |

统一纪律（两侧一致，承 [AI_PLAN.md](AI_PLAN.md) §2 不变量 + [AI_PLAN-WIN.md](AI_PLAN-WIN.md) §3）：

- LLM 不进按键路径；空格永远词库首选；LLM 挂掉静默降级；协议新字段两侧会审；
- GPL 项目（HuoziIME/lime）**只借鉴思路不搬代码**；零新依赖；
- 每项：先失败测试 → 实现 → 实机验证 → 文档同步 → 测试全绿 → 推侧分支 → Linux 原生合并。

### S4. 拍板落位（2026-11-04 更新）

> 功能状态现集中跟踪于 [FEATURES.md](FEATURES.md) §2/§3（2026-11-22 起）；本表为
> 2026-11-04 拍板记录，保留原文。

| 原 # | 问题 | 落位 |
|---|---|---|
| 1 | U1–U7 排序 | 已定（主人定案）：U1→R1、U2→R5、U3→R4、U4→R6、U5→R7、U6→R8（[AI_PLAN-WIN.md](AI_PLAN-WIN.md) §6.2 规划池）；**U7 搁置**——F9 多应用冲突，重启须可配置热键，技术核查存档 FEATURES A3。共享项 Linux 侧排期 = [ROADMAP.md](ROADMAP.md) §3.0.1 S 批次（S1 重排 → S2 拼音纠错 → S3 触发器）；win 自研 R2>R3>R4 |
| 2 | 源码对标深度 | 建议（待点头）：**定向读、不全量对标**——S1 开工读 lime `dict-llm-v1` 实现，S3/R4 开工读 HuoziIME 触发器/KV 复用；GPL 只读不抄 |
| 3 | P3 GRPO 加码 | 维持 AI_PLAN P3 原案（奖励=格式/对应性，GRPO 思路已含），不加码 |
| 4 | bench 口径 | 建议（待点头）：维持 `bench-llm.sh` 现口径，S1 增"候选采纳率"指标；与 lime 对表一次性定性，不常态化 |
| 5 | 万象词库 A/B | R8 远期池；验收线 M1 12 用例 + E2E 不回归 |

### S5. 参考文献增补（接 [AI_PLAN.md](AI_PLAN.md) §7）

- HuoziIME 代码仓库（GPL-3.0，Android/YuyanIme）：https://github.com/Shan-HIT/HuoziIME
- lime（GPL-3.0，Rime Lua 前端 + Node AI 服务器）：https://github.com/xushengfeng/lime
- rime-llm-reranker：https://github.com/FuJiK0/rime-llm-reranker
- rime-wanxiang 万象拼音：https://github.com/amzxyz/rime-wanxiang
- chinese-ime-lm：https://github.com/metasequoiaime/chinese-ime-lm
- 拼音引导 ASR 纠错（Interspeech 2025）：https://www.isca-archive.org/interspeech_2025/zhengjie25_interspeech.pdf
- AttnInput（RWKV 拼音 IME）：https://openreview.net/forum?id=9OxTqscUwi
- LLM-Powered IME（TDCommons 2026）：https://www.tdcommons.org/dpubs_series/11563
- Rambler（CHI 2025）：https://arxiv.org/html/2502.05612v1
- Should We Type or Talk to LLM Agents?（CHI 2026）：https://arxiv.org/abs/2608.03970
- WSTypist（CHI 2026）：https://arxiv.org/html/2602.06489v1
- KeySense（CHI 2026）：https://arxiv.org/abs/2602.12432
- PRIME + LibIME：https://github.com/osfans/PRIME
- windows-chewing-tsf：https://github.com/chewing/windows-chewing-tsf
- tsf-sample-ime：https://github.com/nathancorvussolis/tsf-sample-ime
- fcitx5-windows（not working 存证）：https://github.com/fcitx-contrib/fcitx5-windows

## T. 第三轮：发展现状与趋势全景（2026-11-06）

> 定位：继 AI_PLAN.md §7（第一轮文献打底）、S 节（第二轮 Windows 侧重扫 + U1–U7 落位）
> 之后的第三轮**全景扫描**，回答三问：① 行业与学界现在把输入法做成了什么；
> ② 灵犀站在坐标系哪里；③ 还有哪些方向可以拿来。本文只登记方向、不动代码；
> T§4 提案池 N1–N11 均为**待拍板项**，主人点名后才进
> [ROADMAP.md](ROADMAP.md) S/R 线。（2026-11-06 更新：N1–N5 已拍板进
> [ROADMAP.md](ROADMAP.md) §3.0.1 N 批次，拍板记录见 T§4.1。）检索三路并行：
> 国内产品桌面端 / 学术（2024H2–2026-11）/ 开源生态与 OS 层，全部结论带来源链接。

### T1. 行业现状：2026 年的输入法在变成什么

五条趋势，每条带证据。

#### 趋势 1：解码层从"云端候选"转向"端侧小模型 + 端云结合"

- Windows 11（2025-10 更新批次）：**Fluid Dictation** 用端侧小语言模型
  **Phi Silica** 在全应用范围做语音听写的自动修正（语法/标点/填充词），
  Copilot+ PC 落地（[支持文档](https://support.microsoft.com/zh-tw/accessibility/windows/voice-access/fluid-dictation)、
  [Reuters](https://www.reuters.com/business/microsoft-launches-new-ai-upgrades-windows-11-boosting-copilot-2025-10-16)）；
- 国内输入法把"输入预测增强/离线语音增强"做成可开关的端侧模型项，端云按需切换
  （[键盘之战：AI 重燃输入法江湖](https://www.woshipm.com/share/6361972.html)）；
- 对照灵犀：方向完全一致——4B-Q4+MTP 本地常驻 + 云端多端点兜底链
  （cloud-llm.conf，MiMo/DeepSeek/本地，现役口径见 [USAGE.md](USAGE.md) §4）就是这个形态；
  "whisper→LLM 自动书面化"整理链与 Fluid Dictation 的产品定义几乎逐字相同。

#### 趋势 2：交互范式从"选词"到"生成"，续写/帮写成标配

- 搜狗 16.1（2026-01-23 正式版）：**续写 AI 升级，"句子秒续、段落即成"**；汪仔
  支持窗口跟随+共享应用内容（[升级日志](https://pinyin.sogou.com/changelog.php)）；
  AI 帮写此前已细化为社交/创作/评论/职场四场景
  （[新浪财经 2024-11](https://finance.sina.com.cn/wm/2024-11-26/doc-incxkxsk4177380.shtml)）；
- 百度输入法 6.0+：文心一言接入的「超会写」（润色/改写/高情商沟通）；
- 微信输入法：「问 AI」接 DeepSeek-R1+混元，输入框内问答/翻译/录音笔转写总结
  （[官网](https://z.weixin.qq.com)）；
- 对照灵犀：ghost 续写（P0b，Tab 显式接受）交互同构，但**长度档差一代**
  ——灵犀限 2–10 字短语（N1 长档 10–25 字曾落地默认关，已随 2026-11-28
  A14 撤除），行业已到
  句子/段落级（→N1）。

#### 趋势 3：输入法→AI 入口/Agent 化

- 讯飞输入法 15.0：开放「智能体广场」（创建/下载输入助手），语音「意图成稿」
  （说出需求直接生成文稿）（[官网](https://srf.xunfei.cn)、
  [键盘之战](https://www.woshipm.com/share/6361972.html)）；
- 搜狗汪仔：窗口跟随+共享应用内容=跨应用上下文（[升级日志](https://pinyin.sogou.com/changelog.php)）；
- 行业判断：输入法作为高频交互入口天然适配 Agent 演进
  （[Google Cloud 2026 智能体趋势报告](https://cloud.google.com/resources/content/intl/zh-cn/ai-agent-trends-2026)、
  [Mob 研究院第三方输入法行业洞察](https://www.mob.com/mobdata/report/191)）；
  字节豆包以语义联想切入赛道。

#### 趋势 4：桌面语音听写爆发，"本地化"成为卖点与商业分界

- Wispr Flow（$15/月，云端整理）vs Superwhisper（$8.49/月，全本地 Whisper+LLM、
  离线、可本地 LLM 排版）——同一条"语音→转写→LLM 整理"管线按隐私/价格分化成
  两档产品（[对比评测](https://superwhisper.com/vs/wispr-flow)、[Wispr Flow](https://wisprflow.ai)）；
  国内豆包/通义也上了桌面语音输入（[网易评测转引](https://z.weixin.qq.com)）；
- 对照灵犀：语音线（常驻 whisper-server 本地→4B 整理→上屏，MiMo 云端仅兜底，
  长音频 >60s 分流云端、录音上限 180s）就是 Superwhisper 形态，且多做了一层
  IME 集成（预编辑/候选交互）。

#### 趋势 5：OS 层 AI 抢通用功能位 + 隐私反弹

- Apple Intelligence Writing Tools（macOS 26）：系统级"选中→重写/语气/校对/摘要"，
  覆盖所有可编辑文本（[支持文档](https://support.apple.com/en-mn/guide/mac-help/mchldcd6c260/mac)，
  中文可用性查[功能可用性页](https://www.apple.com/macos/feature-availability)）；
- Windows：Copilot Vision 开放文字输入交互、"Hey Copilot" 唤醒
  （[Windows Blog](https://blogs.windows.com/windows-insider/2025/10/28/copilot-on-windows-vision-with-text-input-begins-rolling-out-to-windows-insiders)、
  [Copilot on Windows](https://www.microsoft.com/en-us/windows/learning-center/copilot-on-windows-11)）；
- 反弹面：搜狗汪仔的推送式 AI 引发"劫持 AI"争议与"如何彻底禁用"热帖
  （[知乎](https://www.zhihu.com/question/1903860201389548284/answer/1914564685396681726)、
  [36氪 2026-05](https://m.36kr.com/p/3801695346401542)）；
- 对灵犀的启示：OS 层抢的是"选中改写"这类**通用**功能位；第三方输入法的差异化
  在**输入过程内**（候选/预编辑/记忆）——汪仔们做不到的"不越界、无弹窗、全程
  本地"正是个人输入法该守成铁律的卖点。

### T2. 学术增量（2024H2–2026-11，13 篇）

> 已知清单（[AI_PLAN.md](AI_PLAN.md) §7 + S§2.3）不重复收录。链接以调研时点可访问为准。

| # | 论文 | 一句话 | 对灵犀 |
|---|---|---|---|
| A1 | [BlockRank](https://arxiv.org/abs/2510.05396)（NeurIPS 2025, Google） | 块内稠密/块间稀疏注意力，listwise 重排开销二次→线性，100 候选 4.7× | 重排升级为模型打分时的端侧延迟可行性证据（N7） |
| A2 | [Personalization of LLMs for Predictive Typing](https://www.keithv.com/pub/personalizationllm/bahmani2026_personalization_llm.pdf)（COLM 2026 WS, Vertanen 组） | 逐用户个性化 LLM 预测收益的**时间序评测协议** | P3 蒸馏验收直接可抄（N5） |
| A3 | [Improved Personalized Typing Predictions via Long Left Context](https://aclanthology.org/2026.winlp-main.11.pdf)（WinLP@ACL 2026） | 超长左上下文提升个性化预测 | 验证把跨句上文喂给旁路 LLM（N8） |
| A4 | [Tap&Say](https://dl.acm.org/doi/10.1145/3706598.3713376)（CHI 2025, Google） | 触摸落点+语音+已有文本多模态进 LLM 纠错 | IME 原生信号（按键不确定度/场景）可喂 prompt（N4） |
| A5 | [Simple-CSC](https://aclanthology.org/2024.emnlp-main.966/)（EMNLP 2024，arXiv:2410.04027） | 免训练免 prompt，LLM 直接改写达 CSC SOTA | 蒸馏模型纠错头的输出形式（N6） |
| A6 | [C2EC](https://arxiv.org/abs/2502.15266)（ACL 2025） | 替换/删字/插字三类错误统一纠正 | 覆盖漏字/错字全谱系的输出后处理（N3） |
| A7 | [ChineseErrorCorrector3-4B](https://arxiv.org/abs/2511.17562)（2025-11） | Qwen3-4B 统一纠错模型，SIGHAN-2015 等四榜第一 | 与现役 4B 同规格的教师模型/对标物（N6） |
| A8 | [多模态特征对 CSC 的影响](https://arxiv.org/abs/2504.07661)（2025-04） | 拼音等来源信息对 LLM 纠错有实证增益 | 支持引擎把拼音传给纠错环节 |
| A9 | [Decopy](https://royalsocietypublishing.org/rsos/article/12/9/250426/235303)（Royal Soc. Open Sci. 2025-09） | 拼音掩码式"先检后纠" | 检测/纠错分离→降低 LLM 调用频次（N3） |
| A10 | [StepWrite](https://arxiv.org/abs/2508.04011)（UIST 2025, CMU） | LLM 自适应规划把口述转结构化文本 | 长口述"意图成稿"参考（讯飞同款方向） |
| A11 | [TalkLess](https://dl.acm.org/doi/10.1145/3746059.3747795)（UIST 2025） | 抽取候选+LLM 精选做语音编辑 | "候选+LLM 精选"同构思想在编辑场景（N2） |
| A12 | [Silent Speech Text Entry with Word Initials](https://dl.acm.org/doi/10.1145/3719160.3736612)（CHI 2025） | 强约束前缀（首字母）+LLM 补全 | 简拼/缩写输入的"约束+生成"路线印证 |
| A13 | [CHAT](https://arxiv.org/html/2602.24245v1)（2026-02） | 分块注意力 transducer 降首 token 延迟 | 流式解码架构参考（仅记录） |

两个**否定性结论**（避免无效投入）：

1. "流式 transducer 拼音 IME"自 RNN-T 路线后**无新论文产出**——灵犀"生成式解码
   不进按键路径"的路线选择与学界现状一致，风险大收益小；
2. Gboard 2024–25 只有工程博客、无新方法论文（个性化沿 ACL 2023 FL+DP 延续）——
   大厂键盘学术侧收敛，创新位在开源与端侧小模型一侧。

### T3. 灵犀当前阶段（坐标系自评）

#### T3.1 按 AI_PLAN §1 演进阶梯

旁路备选 → 带上下文 → 预测续写 → 参与重排 → 用户记忆 → 专项小模型进主路径

**前五档全部达成**（旁路=enhance 停顿触发追加候选+AI直译第 2 位；上文=P0a
50 字；续写=P0b ghost+Tab；重排=P1 两步含片段级 S1；记忆=P2 few-shot+M4 学习），
卡在最后一档的门票 P3 蒸馏（数据积累中，语音侧断供后只剩打字侧）。

#### T3.2 对照行业/学界坐标

| 能力 | 灵犀现状 | 行业坐标 | 判断 |
|---|---|---|---|
| 整句增强 | 4B-Q4+MTP p95 494ms；AI直译第 2 位+片段级重排 | 搜狗/百度云端大模型帮写 | 交互形态弱于（候选区 vs 独立助手），**架构同向且延迟达标** |
| 续写 | ghost 2–10 字短语，Tab 显式接受 | 搜狗 16.1 句子/段落级"秒续" | **差一档长度**（N1 曾落地默认关，已随 A14 撤除） |
| 语音听写 | 本地链 1.2–1.3s 上屏（调研时为三级，CLI 层 2026-11-15 退役后为两级）；长音频 >60s 分流云端（上限 180s） | Fluid Dictation（端侧 SLM）/Superwhisper | **同代**；口述标点/语音编辑齐平偏前 |
| 选中/上句改写 | F9 改写上一段上屏（Linux 已收） | Writing Tools 系统级/Copilot | 形态相同；差系统级选区（动作词表 N2 已收） |
| 个性化 | M4 学习+P2 记忆 few-shot（2000 条 FIFO） | 学术 A2/A3 协议 | 有数据有机制，**缺评测协议与蒸馏兑现**（N5/N6） |
| 跨应用上下文 | 会话内 50 字上文 | 汪仔窗口跟随/HuoziIME MCP | **未做**（N4 轻量起步） |
| Agent 化 | 无（语音命令+F9 是雏形） | 讯飞智能体广场 | 未做（远期 N10） |
| 方言语音 | whisper 中文方言弱，MiMo 云兜底 | 讯飞 202 方言/百度免切换 | 差距存在，云端兜底缓解（N11） |
| 隐私 | 全程本地可自控，无弹窗无上传 | 汪仔争议（反面教材） | **独有优势，守成铁律** |
| 双端同源 | Linux fcitx5 + Windows PIME 同协议 | 各家闭源单平台 | **独有优势** |

一句话定位：**架构上已与行业第一代"AI 输入法"同构（阶梯第五档），差距不在方向
而在三处兑现——续写长度档、蒸馏专项小模型、个性化评测协议**；同时握有行业主流
做不了/不敢做的三张牌：本地、隐私、双端同源。

### T4. 提案池（N1–N12，待拍板）

> 状态跟踪已集中至 [FEATURES.md](FEATURES.md) §2/§3（2026-11-22 起）；本池保留
> 提案正文与依据，状态以 FEATURES 为准。N12 为编号预留空号（实际登记至 N11）。

#### 近期（不动不变量，server/addon 小改）

| # | 提案 | 内容 | 落点 | 依据/风险 |
|---|---|---|---|---|
| N1 | 续写长档 | ghost 加句子级档位（如 Tab 二连接受长档/行带第二槽），默认关 `LINGXI_ENHANCE_GHOST_LONG` | server enhance prompt+protocol 行类型（**新行类型须同步 panel.js 路由**——教训） | 搜狗 16.1 佐证需求；注意力/误上屏风险，沿用专用键显式接受 |
| N2 | 语音编辑动作词表 | 高频动作（更正式/更短/翻译/列表化/口语化）枚举+few-shot 提升小模型稳定性；考察"静默整理"档（免指令自动去填充词，对齐 Fluid Dictation） | voice.rs rewrite prompt | A11 TalkLess；F9 热键冲突教训→动作入口须可配置 |
| N3 | 上屏后纠错门 | 低置信段落"先检后纠"（检=规则/词典校验，纠=LLM），默认关+误纠率验收 | enhance/voice 后处理 | A6/A9；"绝不自作主张改错"是验收红线 |
| N4 | 场景感知上文 | query 附**应用类别**（终端/浏览器/编辑器/IM）作 prompt 场景提示；只传类别不传窗口标题原文（隐私红线） | addon make_query+protocol 新字段（两侧会审） | A4 Tap&Say；为 N9 轻量起步 |
| N5 | 个性化评测协议 | 蒸馏验收抄 A2：按时间序切分 train/eval，量化个性化增益，防时间泄漏 | bench/蒸馏评测脚本 | A2 零代码方法论，先行 |

#### T4.1 拍板记录（2026-11-06）

主人点名 **N1–N5 全部进实施**（近期低成本批次），落位
[ROADMAP.md](ROADMAP.md) §3.0.1 N 批次。N1 接受键拍板 = **Shift+Tab**
（行带第二槽 `⇥⇥`，短档 Tab 不变；Alt+Tab 是窗口切换器不可占用）。
N6–N12 维持待拍板。

#### 中期（与 P3 蒸馏捆绑）

| # | 提案 | 内容 | 依赖 |
|---|---|---|---|
| N6 | 蒸馏任务扩展 | 拼音+上文→整句之外加**续写头+CSC 纠错头**（输出形式抄 A5）；教师=现役 4B（对标 A7 同规格） | P3 数据量达标 |
| N7 | 重排升级 listwise | S1"子串吻合规则"→0.8B 模型打分 listwise（结构参考 A1 线性开销） | P3 p95≤200ms |
| N8 | 长左上下文 | server 侧会话聚合把上文从 50 字扩到跨句多轮（A3 佐证）；缓存键已含上文哈希，防膨胀 | N5 协议先量化 |

#### 远期/观察

- **N9 跨应用上下文**：汪仔窗口跟随/HuoziIME MCP 同款；从 N4 场景标注起步；
  隐私敏感，汪仔争议是前车之鉴；
- **N10 Agent 化**：讯飞智能体广场方向；个人输入法形态存疑，仅记录趋势；
- **N11 本地方言语音**：讯飞 202 方言是云端能力；本地方言模型待观察，MiMo 云兜底已缓解；
- 既有排期不重复：R7 容错解码 FK2C / R8 万象词库 A/B / R9 双拼模糊音撇号 /
  S3 记忆触发器（观察期数据门控）/ R4 TTFC（[ROADMAP.md](ROADMAP.md) §3.0.1）。

#### 不做/警惕（本轮新增否定性结论）

1. **生成式解码进按键路径**——学界该方向无新产出（A13 只是语音侧架构），灵犀不变量正确；
2. **云端候选进第一视线**——与"空格永远词库首选+本地优先"的差异化定位冲突；
3. **推送式 AI 助手/弹窗**——汪仔争议反面教材，功能入口必须显式按键触发；
4. **"万象 AI 大模型"系讹传**——其 `.gram` 是 n-gram 语法模型（RIME-LMDG，
   [实测文章](https://manateelazycat.github.io/2026/03/17/fcitx-best-config)），
   Rime 生态至今没有可用的 LLM 原生重排（lime 系除外），灵犀在 Linux 中文侧
   没有同代竞品。

### T5. 开源生态快照（第三轮增量）

- rime-frost 正在讨论接入大模型（[issue #115](https://github.com/gaboolic/rime-frost/issues/115)）
  ——社区需求存在，尚无可用实现；
- Rust 写的 LLM 日语输入法同时支持 IBus+fcitx5
  （[GitHub topic: fcitx5+rust](https://github.com/topics/fcitx5?l=rust)）——
  "薄前端+进程外 LLM 服务器"与灵犀同构的又一例证；
- fcitx5-Candidate：fcitx5 语音打字插件（智谱 GLM，[同上 topic](https://github.com/topics/fcitx5?l=rust)）
  ——Linux 输入法生态语音线仍稀缺；
- 结论：Linux 桌面"本地 LLM 增强中文输入法"生态位仍是空的，灵犀先发。

### T6. 参考文献（第三轮增补，接 S§5）

行业/产品：

- 搜狗输入法升级日志（16.1 续写 AI/汪仔窗口跟随）：https://pinyin.sogou.com/changelog.php
- 搜狗输入法（微软商店页，AI 帮写/快查清单）：https://apps.microsoft.com/detail/xp8ljrrt557rdl
- 输入即搜索：AI 帮写四场景（新浪财经 2024-11）：https://finance.sina.com.cn/wm/2024-11-26/doc-incxkxsk4177380.shtml
- 当输入法开始劫持 AI（36氪 2026-05）：https://m.36kr.com/p/3801695346401542
- 如何彻底禁用汪仔 AI（知乎热帖，争议存证）：https://www.zhihu.com/question/1903860201389548284/answer/1914564685396681726
- 键盘之战：AI 重燃输入法江湖（讯飞 15.0 智能体广场/意图成稿/豆包切入/端云结合）：https://www.woshipm.com/share/6361972.html
- 讯飞输入法官网：https://srf.xunfei.cn
- 微信输入法官网（问 AI/跨设备/AI 录音笔）：https://z.weixin.qq.com
- Fluid Dictation（Phi Silica 端侧听写修正）：https://support.microsoft.com/zh-tw/accessibility/windows/voice-access/fluid-dictation
- Windows 11 语音输入总览：https://support.microsoft.com/zh-hk/accessibility/windows/use-voice-typing-to-talk-instead-of-type-on-your-pc
- 微软 Windows 11 AI 升级（Reuters 2025-10）：https://www.reuters.com/business/microsoft-launches-new-ai-upgrades-windows-11-boosting-copilot-2025-10-16
- Copilot Vision 文字输入（Windows Insider Blog）：https://blogs.windows.com/windows-insider/2025/10/28/copilot-on-windows-vision-with-text-input-begins-rolling-out-to-windows-insiders
- Copilot on Windows 11（微软学习中心）：https://www.microsoft.com/en-us/windows/learning-center/copilot-on-windows-11
- Apple Writing Tools（macOS 支持文档）：https://support.apple.com/en-mn/guide/mac-help/mchldcd6c260/mac
- Apple 功能可用性页（中文/地区）：https://www.apple.com/macos/feature-availability
- Superwhisper vs Wispr Flow（本地派 vs 云端派）：https://superwhisper.com/vs/wispr-flow
- Google Cloud 2026 AI 智能体趋势报告：https://cloud.google.com/resources/content/intl/zh-cn/ai-agent-trends-2026
- 2024 中国第三方输入法行业洞察（Mob 研究院）：https://www.mob.com/mobdata/report/191

学术：见 T2 表 A1–A13。

生态：

- rime-frost 接入大模型讨论（issue #115）：https://github.com/gaboolic/rime-frost/issues/115
- fcitx5 最佳配置实践（万象 `.gram` 语法模型实配，证"万象 AI 大模型"系讹传）：https://manateelazycat.github.io/2026/03/17/fcitx-best-config
- fcitx5+Rust 生态 topic（LLM 日语输入法/fcitx5-Candidate 语音打字）：https://github.com/topics/fcitx5?l=rust
- 20 Years of Linux Input Method Tweaking（AI 模型集成综述帖）：https://dev.to/lcmd007/20-years-of-linux-input-method-tweaking-from-kernel-drivers-to-ai-models-the-ultimate-form-541d
