# 架构

> 描述**当前**实现。历史设计取舍与实验证据在 history/（git 历史），本文只保留结论。
> 代码路径均相对于仓库根目录。

## 1. 总览

灵犀是“fcitx5 前端 + 独立引擎服务”的结构。fcitx5 进程里只放一个很薄的 C++ addon，
所有词典、分词、打分、LLM、学习都在 Rust 侧；addon 通过 Unix socket 用行分隔 JSON
同步查询。这样改引擎不需要重编 fcitx5 插件，也避免把大词库/模型逻辑塞进输入法进程。

```text
应用（Chrome/编辑器/终端…）
   │  按键 / preedit / commit
   ▼
fcitx5 进程
   ├─ liblingxi.so（addon/lingxi-addon.cpp，InputMethodEngineV2）
   │     ├─ 组合态 buffer、键位、候选表、分页、标点
   │     └─ Unix socket 请求（query/commit）──────┐
   │                                              │
   └─ UI（kimpanel 扩展 或 classicui）◀─ 候选表 ──┘
                                                  │
                                    $XDG_RUNTIME_DIR/lingxi.sock
                                                  ▼
                                      lingxi-server（Rust 常驻）
                                        ├─ lingxi-core 引擎（词典/beam/学习）
                                        ├─ A9 重排（本地旁路线程，:8080）
                                        ├─ 语音（录音/ASR/LLM 整理，2026-11）
                                        └─ 学习器（计数/衰减/持久化）
                                                  │
                          ┌───────────────────────┼───────────────────────┐
                          ▼                       ▼                       ▼
                 ~/.local/state/lingxi/     ~/.local/state/lingxi/    llama-server
                 commits.log                learned.dict.yaml         127.0.0.1:8080
                                           （学习计数真源）
                                                  ▲
                                                  │ 语音链路（左 Ctrl 双击 / VoiceHotkey）
                                    addon ── voice_start/stop/poll ──┐
                                                                     ▼
                                             parec/arecord → whisper.cpp → LLM 整理
                                             （用户级安装，不碰 llama-server）
```

## 2. 代码地图

| 路径 | 职责 |
|---|---|
| `core/src/engine.rs` | 引擎主体：`Engine`、`query`、`beam_paths`、学习覆盖层 `LearnedDict`、`set_learned`；`query_parts` = 整串候选 + 前缀候选块 + 单字溢出（逐字/分词确认，§6.4）；整串路径分词库层/组合层装配（§6.2） |
| `core/src/dict.rs` | Rime dict.yaml 解析、按首音节建索引、`match_span`（含边打边出的末音节前缀匹配） |
| `core/src/syllables.rs` | 426 个音节（含 üe 的 v 形 `lve`/`nve` 与罕用音节）、`is_syllable`、`syllables_with_prefix`、`segment` |
| `core/src/config.rs` | 词典目录/加载顺序（`LINGXI_DICT_DIR` 优先，XDG 兜底）、`load_engine` 启动校验 |
| `server/src/main.rs` | server 入口、socket、连接线程、自动拉起、learn 子命令、`--check`/diagnose |
| `server/src/protocol.rs` | JSON 协议分发、query 响应组装、A9 重排落位（AI↑ 第 2 位） |
| `server/src/local_llm.rs` | A9 本地逐键级 LLM 通道：重排触发条件、缓存/负缓存/熔断、工作线程（`enhance.rs` 已随 2026-11-28 ⇥ 续写撤除删除，`Status`/`fnv1a64` 迁入本文件） |
| `server/src/voice.rs` | 语音录音进程/状态机、whisper ASR、文本清洗、LLM 整理、静音检测、A24 静音自动停（env 门控）+ win 录音树杀/raw_arg 补丁 |
| `server/src/learn.rs` | 学习计数、过滤/封顶、原子写、衰减、commits.log、learn-clear/status |
| `server/src/sync.rs` | 打字数据双机同步合并（`sync-merge` 子命令）：learned 次数取 max，幂等；在线守卫在 main.rs（原 memory.jsonl 合并臂随 2026-11-28 续写撤除出清，A14） |
| `scripts/sync-typing-data.sh` | 双机同步 Linux 侧入口（menu/merge/status；自动停服→合并→归档→通知；中转 `/mnt/SSD/lingxi-sync/`） |
| `scripts/sync-win.ps1` | 双机同步 Windows 侧入口（menu/sync/status；自动停服→`sync-merge <to-win> <from-win>`→裸起后端；两侧对等、无先后，2026-11-24） |
| `server/src/http.rs` | 手写 HTTP 客户端（零第三方依赖） |
| `addon/lingxi-addon.cpp` | fcitx5 addon：状态机、键位、候选表/分页/标点/配置/preedit（AI 行带已随 2026-11-28 续写撤除整链删除） |
| `addon/ipc_client.{h,cpp}` | socket 连接/重连/自动拉起 server、query/commit |
| `addon/lxjson.{h,cpp}` | 协议专用 JSON 解析/拼装（含 `\uXXXX`/代理对） |
| `scripts/install.sh` | 一键构建安装（lingxi-server + addon + 环境 + kimpanel 语音面板 + 重启；旧 CLI 已退役清除） |
| `scripts/install-voice.sh` | 用户级安装 whisper.cpp 运行时 + 中文模型（源码编译 CUDA 版，不 sudo；CPU .deb 形态已于 2026-11-22 移除） |
| `docs/VOICE.md` | 语音输入使用/配置/架构/测试/排障 |
| `scripts/apply-kimpanel-patch.sh` | kimpanel 语音面板安装 + AI 行带补丁退役剥离、session-modes |
| `scripts/e2e_ibus_test.py` | 端到端验收（M2/M3 键路径/M4/P3/语音/A9 重排/逐字确认 等；续写/P0a/P2/N1/N4 段已随 A14 摘除，通过口径=:8080 在线全量，离线时段数动态减少；状态文件 /tmp 隔离，收尾按 environment.d 恢复生产环境） |
| `scripts/e2e_c1_config_test.py` | addon 配置化专项 7 项 |
| `scripts/dict_tools/upgrade_from_rime_ice.py` | rime-ice 上游 cn_dicts 转三列（41448/others 两列补权重、tencent 98万条按字表读音自动注音，多音字 5% 规则+组合上限 4，音节过引擎白名单） |
| `scripts/dict_tools/scel_to_rime.py` | .scel 二进制解析→三列 Rime 格式（拼音表 UTF-16LE @0x1544、词组表 @0x2628/0x26c4、词频取 ext 前 2 字节，多库去重） |
| `scripts/dict_tools/clean_dicts.py` | 词库 v3 清洗（2026-12-04）：以在役两文件为基准过滤人名/破句/书影名/标题/歌词/机构/长句，community 搜狗层整层撤除；确定性可双机重放，学习词 weight>=100000 恒保留；默认 dry-run 出报告 |
| `patches/kimpanel-ai-band.patch` | kimpanel AI 行带补丁（2026-11-28 已退役，保留入库仅作历史档案——apply 脚本已改按锚点外科摘除，不再走 `patch -R`；`voicePanel.js` 语音胶囊不受影响） |
| `data/overrides.dict.yaml` | 手工词频覆盖（入库；`灵犀`、`率→lv` 等）；本机学习计数真源在 `$XDG_STATE_HOME/lingxi/learned.dict.yaml`（XDG 化，迁移标记文件已于 2026-11-22 精简轮清除） |

## 3. 运行时与数据路径

| 数据 | 路径 | 说明 |
|---|---|---|
| 系统词典 | `~/.local/share/lingxi/cn_dicts/`（`LINGXI_DICT_DIR` 可覆盖；实体 `/mnt/SSD/lingxi-dicts`，原路径为 symlink，与 Windows junction → `D:\dev\lingxi-dicts` 同构） | **词库 v3 两文件**（2026-12-04 现役，合计 1,898,783 条）：core（v2 八文件合并+个人固化层，清洗后 1,861,267 条）/ community（41448 单字层 37,516 条；搜狗层已随 v3 清洗整层撤除）。换装/回滚/重放见 INSTALL.md §2.1–2.2；`core/src/config.rs` 定义默认目录 |
| 覆盖词典 | `<repo>/data/overrides.dict.yaml` | 编译期 `CARGO_MANIFEST_DIR` 相对定位；同 (词,拼音) 优先于系统词典 |
| 学习计数 | `~/.local/state/lingxi/learned.dict.yaml` | 4 列：词/拼音/次数/最后更新日（拼音列=规范学习键保撇号，2026-12-09 拍板）；原子写；`learn-clear` 删文件（2026-11-05 XDG 化；仓库 `data/` 迁移标记文件已于 2026-11-22 精简轮清除） |
| 上屏审计 | `~/.local/state/lingxi/commits.log` | `ts\tinput\ttext`（两列历史续写审计行随 2026-11-28 续写撤除绝迹、解析容忍保留），10MB 轮转；只审计，不参与播种 |
| socket | `$XDG_RUNTIME_DIR/lingxi.sock` | 默认 `/run/user/1000/lingxi.sock` |
| 语音运行时 | `~/.local/share/lingxi/voice/` | `cuda/`（CUDA 编译产物，唯一本地形态）、`bin/whisper-cli-cuda` 包装（自检/手工排障）、`models/ggml-*.bin`、`voice.json`、`src/` 源码缓存 |
| addon 库 | `~/.local/lib/fcitx5/liblingxi.so` | 用户级安装；`Library=` 写绝对路径 |
| addon 注册 | `~/.local/share/fcitx5/addon/lingxi.conf` | `OnDemand=False`；`Configurable=True` |
| 输入法条目 | `~/.local/share/fcitx5/inputmethod/lingxi.conf` | `Addon=lingxi`；`Configurable=True`（缺了配置接线会失效） |
| addon 配置 | `~/.config/fcitx5/conf/lingxi.conf` | `SocketPath`、`ServerCommand`（空=默认）、`VoiceCtrlDouble`（双击左 Ctrl 语音，默认开；A24 改双击+改键，窗 500ms）、`VoiceHotkey`（自定义语音触发键，A25 缺省空=不启用，硬编码 Alt+Space/Ctrl+Alt+V 同日撤除）、`OpenSettings`（ExternalOption 启动按钮 → fcitx5 配置工具「灵犀」页拉起 `lingxi-settings`，2026-12-24；无 save 值）；可选文件，保存过配置才生成 |
| 设置界面 | `~/.local/lib/lingxi-settings/`（`lxconf.py` 逻辑 + `lingxi-settings.py` UI）+ `~/.local/bin/lingxi-settings` 启动器 + `~/.local/share/applications/org.lingxi.Settings.desktop` | 2026-12-24「灵犀输入法设置」四页（输入/逐键重排/语音/模型配置）；改动即存：input.conf 300ms 热重载、addon conf 写后 ReloadAddonConfig、两链 server 现读；`--dry-run` 无头自检（只读） |
| 行带样式 | `~/.config/lingxi/band.json` | **已退役**（AI 行带随 2026-11-28 续写撤除消失，A14；残留文件无消费方） |
| 会话环境 | `~/.config/environment.d/90-input-method.conf` | GTK/Qt/XMODIFIERS 等 + `LINGXI_*`（LLM 端点/常驻 ASR/云端链）——LINGXI_* 生产权威注入点，登录时生效 |

## 4. 一次查询的完整路径

1. **按键**进入 `LingxiEngine::keyEvent`（`addon/lingxi-addon.cpp`）。
2. 字母键追加到 `state->buffer`（最多 64 字节）；退格/ESC/标点/数字/翻页等走各自分支。
3. 组合态变化 → `refresh(ic, 1)` → `updatePanel`：
   - 设置 client preedit（拼音下划线）；不支持 client preedit 的应用在候选窗上方显示；
   - `IpcClient::query(buffer, kQueryLimit=50)` 同步请求 server；
   - 结果存入 `state->all_cands`，`rebuildCandidates` 建 `CommonCandidateList`。
4. server 的 `protocol::handle(Query)`：
   - `engine.query_parts(input, limit)` 返回 (整串候选, 前缀块, 单字溢出)（partial
     请求声明时；块插在词库区第 10 条之后，溢出追加在列表末尾）；
   - `local.on_query_rerank(...)` 只查缓存/判条件/入队，**不等 LLM**；ready 时
     AI↑ 词提到第 2 位（第 1 位/空格语义不变，数字键仍纯词库）。
   - （2026-11-28 ⇥ 续写撤除，FEATURES §4 A14：原「enhancer.on_query 缓存/
     续写槽追加」整链删除——2026-11-26 A13 已先撤整句/S1/直译行。）
5. addon 把候选表交给当前 UI：kimpanel 走 `org.kde.impanel2.SetLookupTable`
   方法调用；classicui 由 fcitx5 自己渲染。
6. 选词 → `commit(ic, text)`：`ic->commitString(text)` + `client_.sendCommit(text, buffer)`
   → server 打点并学习 → `refresh` 清组合态。

> 按键路径是同步 IPC；实测引擎 query 约 0.3–0.9ms、IPC 约 0.03ms，逐键最慢 <10ms。
> 不要在按键路径上加 IO/锁等待；LLM 已旁路。

## 5. IPC 协议（行分隔 JSON）

详见 `server/src/protocol.rs`、`addon/lxjson.cpp`、`addon/ipc_client.cpp`。

```jsonc
// 查询
{"op":"query","input":"lingxi","limit":50}
{"ok":true,"candidates":[{"text":"灵犀","comment":null}, ...],"rerank":"off|pending|ready"}

// 上屏（input 可选；旧 addon 不带 input 只打点不学习）
{"op":"commit","text":"灵犀","input":"lingxi"}
{"ok":true}

{"op":"ping"}                 {"ok":true}
{"op":"learn_clear"}          {"ok":true,"cleared":N}
{"op":"learn_status"}         {"ok":true,"entries":N,"cap":30,"unit":100000.0,"log_bytes":..,"log_learn_lines":..}

// 语音输入（2026-11；旧 addon 不发这些 op）
{"op":"voice_start"}          {"ok":true,"state":"recording"}
{"op":"voice_stop"}           {"ok":true,"state":"processing"}
{"op":"voice_poll"}           {"ok":true,"state":"processing|ready|error|idle",
                               "text":"...","raw":"...","error":"...","elapsed_ms":123,"llm_used":true}
{"op":"voice_cancel"}         {"ok":true,"state":"idle"}
```

- `voice_poll` 的 `ready/error` 只交付一次，取走后回到 `idle`；录音/识别在
  server 侧异步，addon 的请求都是毫秒级，不在按键路径等 ASR/LLM。
- 语音文本上屏走普通 `commit`（`input` 为空）：**不落盘**（2026-11-05 定案，
  审计日志对 voice 全跳过），不进个人学习。

- `limit` 服务端钳制到 `[1,50]`；addon 固定传 50。2026-12-04 候选不修剪起
  `limit` = **组合层上限**：整串命中的词库词全量下发、不受它约束（单音节输入
  = 该音节全部单字，`yi` 823 条），响应条数可超过 `limit`，前端按列表实际长度分页。
- **前缀候选**（逐字/分词确认，2026-11-26；**两端前端都已带 `partial:true`**
  ——win `ime_lingxi.py` 与 Linux addon 同日跟送，FEATURES §4 A12）：query
  请求带 `"partial":true` 才下发。

  ```jsonc
  // 查询（声明认得前缀候选的前端才带 partial）
  {"op":"query","input":"yisheng","limit":50,"partial":true}
  {"ok":true,"candidates":[ …前 10 条整串候选…,
    {"text":"一","comment":null,"partial":2}, {"text":"以","comment":null,"partial":2}, …,
    …第 11 条起的整串候选…,
    {"text":"疑","comment":null,"partial":2}, …],"rerank":"off"}
  ```

  - `partial` 键只出现在前缀候选上，值 = 该候选消耗的**原始输入字符数**
    （全拼=字母数、跳过分隔撇号；双拼=键数）——前端据此把组合切成
    "已选段 / 剩余拼音"，不自己解码；
  - 块固定插在词库区第 10 条之后（整串候选不足 10 条则紧跟其后）：第 1 位与
    首页 10 条不受影响（空格/数字键语义不变；原「AI 行带之前」一条随 2026-11-28
    续写撤除消亡——行带没了插位恒为 min(列表长, 10)）；
  - **单字溢出**（候选不修剪，2026-12-04）：首音节块里放不下的其余**有字频**
    单字，带同样的 `partial` 键追加在整个列表**末尾**（前缀块与其后的整串候选
    不动）。前端语义与块内前缀候选完全相同（选中 = 逐字确认）；「单字区起点」
    只认第一段带 `partial` 的连续区，溢出不参与页锁与 `·单字` 路标；
  - 选中前缀候选**不结束组合**：已选文本固定、剩余拼音继续 query；最后
    一步 commit 带**完整拼音**（`{"op":"commit","text":"朱元璋","input":"zhuyuanzhang"}`），
    学习器学到的是整词；
  - 不带 `partial` 字段的请求 = 不下发（块与溢出都不算），响应里没有 `partial`
    键（旧前端把前缀候选当整串候选选会丢掉剩余拼音，所以不能默认下发）。
- 失败返回 `{"ok":false,"error":"..."}`；addon 对连接/解析失败静默降级为空候选。
- `comment` 是机器标记：现役只剩重排提升词的 `AI↑`（续写槽 `续写`/`续写长`
  与整句注记 `整句①`…⑤ 已分别随 2026-11-28 A14 / 2026-11-26 A13 撤除消亡）；
  **addon 不把它显示给 UI**。
- 协议无状态：addon 每键带全量 buffer；server 不保存组合态。

## 6. 引擎

### 6.1 词典与切分

- 加载顺序（高→低）：overrides → core → community（词库 v3 两文件，2026-12-04 清洗）；
  同 (词, 拼音) 只保留先加载的。
- 每条词条按首音节进 `by_first` 桶；`DictEntry` 预存 `py_joined`、`score=ln(weight+1)`、
  音节数、末音节长度（热路径不重复算）。
- `normalize`：小写化、去非法字符（**保留撇号**——音节强制切分提示，R9/#9）、
  `v` 视为 `ü`（音节表用 `v`）；A9 重排的缓存键再过 `strip_apostrophes` 归一；
  学习键 = `canonical_input` 规范键**保留撇号**（2026-12-09 拍板：`xi'an` 与
  `xian` 独立键、墙是语义，ROADMAP #9，Linux 合并轮统一；增强/bench 已随
  A13 撤除消亡）。
- `match_span`：中间音节必须精确且落在合法切分点；末音节允许“输入是前缀”的部分匹配
  （边打边出，如 `zhongg` 末尾 `g` → `g*` 音节）。3+ 音节词的末音节要求已输入
  ≥2 个字母（`shijian` 不得命中只打了 `n` 的 是佳能 `shi jia neng`；1–2 音节词
  保持 `zhongg→中国` 既有行为）。匹配内核统一在 `dict::walk_entry`（学习条目同源，
  消镜像双写）；音节间撇号=强制切分提示（`seg_starts` 撇号位直达下一边界），
  跨撇号的单音节边（xian→先）被"含撇号切片非法"自然阻断。

### 6.2 beam 搜索与打分

`Engine::query(input, limit)`：

1. `beam(norm)` 在音节切分 DAG 上做 beam 搜索：
   - 每个位置保留最多 `BEAM=32` 个路径；
   - 每个位置最多展开 `top-64` 条边（按 `ln(weight+1)`），避免高频音节×路径爆炸；
   - 路径分数 = `Σ(ln(weight+1) - ln(weight_sum))`（`weight_sum` 是全语料权重和，
     不是条目数——M1 实测“按音节数归一”更差，见 `history/PROGRESS.md`（git 历史））；
   - 末尾不完整音节时，额外把最近切点的候选并入（边打边出）。
2. **分层装配**（候选不修剪，2026-12-04，FEATURES §4 A15）：串尾位整池按路径
   构成分两层、各自按分降序——
   - **词库层** = 恰好一条**精确**边的路径：整串命中的词库词/学习词（单音节
     输入 = 该音节全部单字，含字频 0 的生僻字）。**永不剪**：不受 `limit` 约束，
     整体排在组合层之前（先查词库）；
   - **组合层** = 其余：多边拼凑、末音节部分匹配的补全（边打边出）、cut 回退
     （`zhongg` 的 中）。保持原分数序，填到 `limit` 为止；
   - 候选质量（ROADMAP #8）的单字惩罚与相对阈值**只作用于组合层**，阈值基线
     仍是全局首位——从前学习词把首位抬高会连坐低权重词库词整词出池
     （「多氟多」实例）。`LINGXI_CAND_QUALITY=0` 回滚时不分层、纯概率序。
   - 补全与回退留在组合层的取舍：精确命中排在它们之前——`shiji` 首选 实际
     （不再是 时间 这类补全词）、`dang` 首选 当（不再是 但 这类回退字），
     与主流输入法一致；`zhongg→中` 这类无精确命中的输入首位不变。
3. 去重、过滤空串（纯前缀输入的 `dp[0]` 空路径曾产生空候选，P3 已修）。
4. 若不足 `limit`，`fill_abbrev` 用首字母缩写补位（`sj` → 实践/时间）：
   音节数必须等于字母数、逐音节首字母相等；权重降序，排在全文候选之后。
5. 学习层：`beam` 开头克隆 `Arc<LearnedDict>` 快照，学习条目作为额外边并入
   （匹配规则同 `match_span`；空层零开销）。

> `diagnose` 子命令（§3.3 排障）走同一套分层：每行带「词库/组合」层标记。

### 6.4 前缀候选块（逐字/分词确认，2026-11-26）

生僻词/人名输入（`zhuyuanzhang`）的整串池没有目标词（近音词「朱院长」与单字拼凑），没有
一个单字可选。`Engine::query_parts(p, limit)` 在**同一次 beam** 上多返回一份
前缀候选块与一段单字溢出（都是 `PrefixCandidate{text, raw_len}`），整串候选与
`query_prepared` 逐项一致——块复用 `dp` 的中间切点，零额外搜索：

1. **首音节各切法的单字**：`flat[..b]` 自成音节（模糊音口径）的原始键串对齐
   边界（`Prepared.bounds`：全拼每个字母一条、双拼每个两键组一条），**最长
   切法在前**——主组一页 10 条，短切法备选组跟在后面（各 4 条，至多 2 组）：
   切分一贯最长匹配优先（tianya 的首音节是 tian），但 fangan 的"反"（fan）也
   要够得着。只收单词条边（经更短切法拼出的 提+安 不算）；撇号墙内的边界
   出局（xi'an 只剩 xi）。
2. **主首音节之后的纯词前缀**（北京 / 中国）：全是词边的路径，按组内最优
   分数取 2 组 × 5 条、分数高的在前（切分歧义下按位置排会让同音前缀抢名额：
   beijingzhake 里 北京 组必须压过更近的 北吉 组）。
3. **单字溢出**（候选不修剪，2026-12-04）：上述各切法里没进块的其余**有字频**
   单字，取自引擎构造期建好的词库单字索引（`Engine::singles`：每个音节桶里
   恰好一个字的条目，按分降序；学习层单字按有效分即时合并，模糊音开时合并
   等价音节），与块及彼此去重后按分降序，`raw_len` 沿用该切法的边界。从前这些
   字被 `BEAM`/边剪枝挡在池外、结构性翻不到（`ge` 的 滆 排音节第 34）。字频
   为 0 的生僻字不进溢出——单独输入该音节时随词库层全量给出。

块内按分数降序（学习提权自然生效），跨组同文本去重，不经 §3.3 质量过滤；
单音节输入（最长切法即整串）不出块。`raw_len` 是**原始键串**长度，双拼下
`shuangpin::decode_bounds` 负责两键组对齐（引擎切分点在 flat 上算，可能与
键组错位：an+gan 的 flat 可切 ang|an）。下发规则与前端语义见 §5。

> 块为什么不直接取索引前 10（2026-12-04 实测否决）：块取 `dp[b]` 的 beam
> 幸存路径，是一道天然的「常用度」过滤——主切法的生僻字（`ninihao` 的 nin：
> 㤛䋻䚾…，字频个位数）排不进幸存者；换成索引前 10 它们就占满主组，把备选
> 切法的常用字（你 尼 泥 逆）和纯词前缀（妮妮 / 北京）从第 2 页挤到第 3 页。
> 故块保持 2026-11-26 落地时的取法逐项不变，只有溢出走索引。

### 6.3 热更新

学习不重载词典：`Engine::set_learned(entries, unit)` 构造新的 `Arc<LearnedDict>`
后整体换指针；query 在每次搜索开始时快照一次，热路径零锁等待、零 IO。
实测生效 0.018s（预算 5s）。

## 7. addon

### 7.1 状态

`LingxiState`（每个 fcitx InputContext 一份）：

- `buffer`：组合拼音（小写 ASCII，≤64 字节）；
- `english`：Shift 点按切换的中英态；
- `shiftArmed`：Shift 点按检测；
- `rerank`：上次 query 的 A9 重排状态 `off/pending/ready`（enhance/ghost_slot
  等续写状态已随 2026-11-28 续写撤除删除，A14）；
- `context`：会话上文尾部 50 字（P0a；A14 后供 A9 重排个性化）；
- `all_cands`：完整候选缓存（词库命中的词全量 + 组合层补到 50 条，2026-12-04
  起不再封顶 50 条）；
- `punc_panel/punc_cands`：标点多候选面板；
- **逐字/分词确认（A12，2026-11-26）**：`picks`（已选段列表，每段 =
  (已选文本, 该段消耗的原始键串)）、`fixed`（已选段文本拼接）、`src_done`
  （已选段消耗的原始拼音）。三者只在组合态内有意义，组合上屏 / `Esc` /
  失焦 `reset` 一律清空；`buffer` 始终是**剩余拼音**（光标在其中）。

### 7.2 键位（当前实现）

| 键 | 行为 |
|---|---|
| `a-z` | 进组合态，每键全量 query（字母插在组合内光标处） |
| `←`/`→`/`Home`/`End` | 组合内移动光标（零 IPC，只重设 preedit；旧实现方向键会把原始拼音顶上屏） |
| `Delete` | 删组合内光标后字符（退格删光标前字符） |
| `1-9` | 选当前页第 1–9 个词库候选（纯词库）；命中带 `partial` 的前缀候选 = 逐字确认（不结束组合） |
| `0` | 选第 10 个词库候选（没有则无操作）；同上可选中前缀候选 |
| `Space` | 上屏当前游标候选（前缀候选同样只选不结束组合）；无组合态放行给应用 |
| `PgUp/PgDn`、`↑/↓`、`-`/`=` | 组合态翻页（`-`/`↑` 上一页，`=`/`↓` 下一页）；单页时吞掉不误触 |
| `Shift` 点按 | 中英切换；切英文前把当前组合按默认候选上屏。**一次结束组合**的动作只认整串候选：页首选落在单字区时退回整串首选（全局第一条整串候选），不会只上半个输入、丢掉剩余拼音（原「Tab 接受续写」随 2026-11-28 续写撤除消亡，Tab 归还应用） |
| `Esc` | 清组合态（含已选段）；空组合放行 |
| `Enter` | 无候选/组合态时原样上屏拼音；逐字确认中途 = 「已选字 + 剩余拼音」，**不带 input 不进学习** |
| `Home` 后 `BackSpace` | 逐字确认中途撤销最后一个已选段（剩余拼音删空同理：退回该段原始键串、组合不清） |
| 标点/符号 | 组合先上屏，再走 punctuation 模块；≥3 候选的标点会弹数字键面板 |
| `Ctrl/Alt/Super` 组合 | 一律放行（不抢浏览器/系统快捷键；组合态原样保留，不结束组合） |

### 7.3 候选表与分页

- server 一次给整批候选（词库命中的词全量 + 组合层补到 50 条；单音节 = 该
  音节全部单字）；每页 **10 个候选 + 1 行翻页提示**：
  - 标签 `1. `…`9. `、`0. `、`▸ `；
  - 翻页行是 `LingxiPageCandidate`，鼠标点选/`0` 之外的键不选它；只在“满 10 条的
    非末页”插入，保证它永远位于页内第 11 格，标签不会被数字键错标；
  - 用 `CommonCandidateList` **原生分页**（`setPageSize(11)`），`hasPrev/hasNext`
    正确、每页编号自动重排；翻页只 `setPage`，零 IPC、preedit 不动；
  - 追加用 `totalSize()` 而不是 `size()`（后者是页内条数，分页后会插错位置）。
- 标点面板：单页，数字 1–9；`commitSilent` 上屏，不写 commits.log、不进学习。

### 7.4 preedit 与 UI

- 支持 client preedit 的应用：拼音下划线内联；不支持的应用：候选窗上方显示。
- `updatePreedit()` 必须调用，否则拼音既不内联也无兜底（M2 实机 bug）。
- 空闲定时器：350ms 首查、之后 250ms 步进，直到 rerank 非 pending（A9）；
  任何改变组合态的键取消并重排；回调不持旧 IC 指针，每次取
  `instance_->mostRecentInputContext()`。

### 7.5 配置

- `~/.config/fcitx5/conf/lingxi.conf`（fcitx5 官方 Configuration）：
  `SocketPath` / `ServerCommand`，空=默认。addon 启动期自读（fcitx5 5.1.19 不在
  加载期推 setConfig），`setConfig` 保留给 configtool 运行时推送。
- `inputmethod/lingxi.conf` 的 `Configurable=True` 与 addon conf 的
  `Configurable=True` 是两个独立开关，缺一个配置接线就不完整。

### 7.6 逐字/分词确认（A12，2026-11-26）

打生僻词/人名（`zhuyuanzhang` → 朱元璋）时整串池里没有目标词。addon 的
query **恒带 `"partial":true`**（§5；server 侧前缀块计算约 +0.1ms，实测不改
延迟口径），`LingxiCandidateWord` 带 `partial`（0 = 整串），选中走
`choosePartial()`：

- **选中前缀候选不结束组合**：`(text, raw)` 进 `picks`、`fixed += text`、
  `src_done += raw`、`buffer.erase(0, n)`、光标落到剩余段尾 → `refresh` 重查。
  `n` 必须真能把组合切成「前半 / 剩余」（`0 < n < buffer.size()`），否则按整串
  候选处理——绝不只上一半就丢掉剩余拼音。
- **锁页**：`rebuildCandidates` 在 `picks` 非空时 `gotoPage(blockStart/10)`，
  继续输入/退格每次都落回单字区那一页（逐字连选不用翻页）；`PgUp` 仍可回首页，
  下一键再锁回。首页翻页行在「下一页正好是单字区」时带 **`·单字`** 路标
  （单字区自己翻页不重复提示）。
- **preedit** = `fixed`（不加下划线）+ `buffer`（下划线），光标按字符数落在
  剩余段内（`utf8_char_count(fixed) + buf_pos`）。
- **收尾**：选整串候选、或剩余拼音只剩一个音节（单音节不出前缀块）→ `commit()`
  拼 `fixed + 候选` 上屏、`input = src_done + buffer`（**完整原始拼音**）→
  学习器学到整词（朱元璋 ↔ zhuyuanzhang），下次首选。
- **一次结束组合的动作**（标点 / `Shift` 切英文 / 无候选兜底）
  走 `leadText()`：页首选是整串候选就用它，落在前缀块（或翻页行）上则退回全局
  第一条整串候选；`Enter` 与放行键走 `commitRawComposition()`——原样上屏
  「已选字 + 剩余拼音」且**不带 input**（「朱yuanzhang」不是词：不打点、不学习；
  server 对空 input 的 commit 按语音类跳过落盘，口径与 win 一致）。
- **回退**：`Home` 后 `BackSpace` 撤销最后一个已选段（`pops` 出 (text, raw)
  原样拼回，光标停在该段之后），剩余拼音删空同理；`Esc` / 失焦 `reset` 整体清空。
- **单字溢出**（候选不修剪，2026-12-04）：server 在列表末尾追加带 `partial` 的
  其余有字频单字（§5），addon 无需改动即按前缀候选处理——逐条 `partial` 字段
  驱动 `choosePartial()`，`blockStart` 取首个带 `partial` 的下标（溢出不参与
  页锁与 `·单字` 路标），页数按 `all_cands` 实际长度算。两端均已落地并经实机验证
  （win 2026-12-04 先行，Linux 同日合并轮吸收）。

**AI 模式形态定案（已随 2026-11-28 续写撤除消亡，存档）**：原 `updatePanel` 在
`hasAiCandidate()` 为真时把前缀候选整段丢掉（AI 模式整表 = 词库 9 条 + 续写
槽，键位/形态/触发面/零侵入四条理由）。⇥ 续写撤除（A14）后该形态不复存在，
前缀块恒在词库区首页之后一页。

## 8. server

- `main`：加载引擎（`config::load_engine` 会校验系统词典存在）→ `Learner::new`
  播种 → `VoiceEngine` → 绑定 socket → 每连接一线程（P2 用户记忆 `Memory::new`
  与续写 `Enhancer` 已随 2026-11-28 续写撤除整链删除，A14）。
- 启动时若 socket 已存在且 ping 通，直接退出（避免双实例）；残留 socket 则删除重建。
- `fork_daemon` 由 addon 拉起；连不上时 addon 节流重试并走桌面通知。
- `protocol`：query 同步；commit 同步打点+学习（µs 级换 Arc + O(1) 追加一行）
  + 原子写文件；learn 在线走 IPC，离线子命令
  （`lingxi-server learn-status` 等）直接操作文件。
- `local_llm`（A9）：单工作线程 + 最新任务槽（新任务顶掉旧任务，不排队）；
  缓存 512 条（超限整体清空）；负缓存/熔断不落盘；连续 3 败熔断 30s。
  （原 `enhance` 续写线程/持久缓存随 2026-11-28 续写撤除整链删除。）
- 默认 LLM 配置：`LINGXI_LOCAL_LLM_URL=http://127.0.0.1:8080`（A9 重排）、
  `LINGXI_LOCAL_AI=0` 整体关闭；语音整理走 `LINGXI_VOICE_LLM_URL`（回落
  `LINGXI_LLM_URL`）。修改后需重启 server（addon 会在下次查询自动拉起）。
  A9 其余旋钮（`LINGXI_LOCAL_LLM_CHAIN/MODEL/API_KEY` 覆盖 local-llm.conf，
  `LINGXI_LOCAL_RERANK_TIMEOUT_MS=250` / `MIN_CANDS=3` / `MIN_SYL=2` 触发与
  超时阈值）定义在 `server/src/local_llm.rs` 头注与 Config。
- 云端端点（2026-11-05 吸收 win 侧"端点即配置"机制；现役消费方=语音，
  续写已撤）：`LINGXI_VOICE_LLM_URL` 接受 `https://` 完整端点（URL 自带路径即
  完整请求路径）与 `LINGXI_VOICE_LLM_API_KEY` / `LINGXI_VOICE_LLM_MODEL`。
  http 且无 key → 手写 TcpStream（`http.rs`，零依赖红线不动）；https 或带
  key → 系统 curl 子进程（`https.rs`，TLS/证书/代理交给系统）。失败一律
  Err → 既有降级语义（语音回退 ASR 原文），不弹错误。
- 语音兜底链（`llm_chain.rs`，主人定案多平台防单点故障）：链文件按节列
  平台（Linux=`~/.config/lingxi/cloud-llm.conf`；win=`%LOCALAPPDATA%\lingxi\
  cloud-llm.conf`），cleanup/rewrite 按序传输兜底；文件有效取代 env 单端点，
  每次调用前现读（改 key 保存即生效）；垃圾输出不算传输失败，走既有
  sanitize 语义。win 侧 2026-12-21 拍板整理链纯云端两级、本地节默认撤出链
  （断网无需整理，失败上屏 ASR 原文）；**Linux 本机保留「本地兜底」节点勾选
  在链尾**（2026-12-24 主人选定，迁移零行为变化）。**两端图形入口**：
  win=WPF「灵犀输入法配置」三页；Linux=2026-12-24「灵犀输入法设置」
  （`settings/`，GTK4+libadwaita）——清单/使用分离同构：清单
  `cloud-models.conf`（server 不读）按平台一行，勾选序生成两条服务链
  （`cloud-llm.conf` 整理 + `cloud-asr.conf` 识别），逻辑函数与 win
  `edit-llm-config.ps1` 同语义移植（`settings/lxconf.py`）。
- 历史注记：P2 用户记忆（`server/src/memory.rs`，memory.jsonl + few-shot）与
  续写 `enhance.rs` 已于 2026-11-28 随 ⇥ 续写撤除整链删除（FEATURES §4 A14）
  ——记忆唯一 LLM 消费方就是续写 prompt；盘上 memory.jsonl 数据不动成档案。

## 9. LLM 通道（续写已撤除；现役 = A9 重排 + 语音整理）

> 原名「LLM 整句与 AI 行带」→「LLM 续写与 AI 行带」。**2026-11-26 整句撤除**
> （FEATURES §4 A13，主人实机判定无用）：整句行带 ✨、AI 直译行、S1 片段级
> 重排整条删除。**2026-11-28 ⇥ 续写撤除**（FEATURES §4 A14，主人实机判定
> 鸡肋）：续写槽/Tab·Shift+Tab 接受/P2 记忆 few-shot/N4 场景感知/dictLimit/
> 续写缓存与熔断整链删除；kimpanel AI 行带补丁退役。本节只剩现役通道。
> 撤除前的触发/调用/追加/行带细节见 git 历史。

- **A9 重排**（`server/src/local_llm.rs`，详见 FEATURES §4 A9）：本地 :8080
  常驻模型逐键打分 top-5 候选，选中词提升到第 2 位（comment="AI↑"）；
  第 1 位/空格永不参与，数字键仍纯词库，AI 不合成词条只改序；prompt 的
  「上下文」行消费 P0a 会话上文（两端前端持续上报）。
- **语音整理**（`server/src/voice.rs`，两端现役——A24 后 win 恢复）：见 §12。

## 10. 学习

- **信号**：commit 的 `(input, text)`，input=上屏时刻全量组合拼音。
- **逐字/分词确认**（§6.4）：中途选的单字不单独 commit，最后一次 commit 的
  input = 已选段拼音 + 剩余拼音（完整），学的是整词；中途 Enter 原样上屏
  不带 input、不学（「朱yuanzhang」不是词）。
- **过滤**：text 非空且含 CJK；input 必须能完整切分（`syllables::segment`）；
  不满足则只打点不学习。
- **计数**：`(规范学习键, 词)` → count，封顶 30；规范学习键 = canonical_input
  保撇号（`xi'an` 与 `xian` 两条，2026-12-09 拍板）；文件 4 列带最后更新日，
  拼音列自 2026-12-09 存规范键原样（旧空格分行两读兼容零迁移）。
- **权重**：`词库原权重 + count × LINGXI_LEARN_UNIT`（默认 100000）；分母不并入
  学习权重（个人信号不稀释全语料概率）。
- **衰减**：每满 `LINGXI_DECAY_HALFLIFE_DAYS`（默认 30，0=关）count 减半，0 删条；
  按各条目自己的最后更新日计（写盘保留每条的日期，2026-11-24 修复：此前全文件
  盖当天，重启即重置全部衰减计时）；启动播种与每 24h 后台线程各检查一次，
  有变化才原子写回。
- **持久化**：文件是计数真源，commits.log 只审计；`learn-clear` 删除学习文件并清掉
  log 的三列学习行（两列旧行保留）。
- **CLI**：`lingxi-server learn-status` / `learn-clear`；在线走 IPC（避免 CLI 删文件被
  内存计数写回），离线才直接操作文件；在线但对端是旧二进制时明确报错退出。

## 11. 不变量（改代码时不要破坏）

1. **按键路径零影响**：每键 <10ms；不在按键路径做 LLM/磁盘/长锁。
2. **第 1 位恒词库首选**；空格永远上屏词库首选（原续写槽不变量随 2026-11-28
   续写撤除消亡，重排同守此界：AI↑ 只到第 2 位）。
3. **数字键 1–9/0 只选词库候选**；AI 不合成词条（重排只改序）（Alt+N 键位与
   整句 2026-11-06 撤键 / 2026-11-26 撤整句终结；续写 ⇥/⇥⇥ 专用键 2026-11-28
   撤除终结）。
4. **翻页零 IPC**：翻页只改候选表页码，不动 preedit、不重新 query。
5. **协议向后兼容**：新增字段可忽略；旧 addon 不带 `input` 时只打点不学习。
6. **不新增系统级第三方依赖**；Rust 依赖保持最小（server 只有 serde_json 等既有依赖）。
7. **不 sudo、不动 fcitx5-live、不 kill 真实 llama-server**。
8. **学习数据可一键清空**；清空必须同时覆盖内存/文件/log 学习行。
9. **语音不阻塞按键路径**：addon 只发 start/stop/poll 短请求，ASR/LLM 在 server
   线程；录音/识别中吞普通键但放行 Ctrl/Alt/Super。
10. **不修改/重启 llama-server**：语音整理只发普通 HTTP 请求；失败/超时回退
    ASR 原文，绝不把错误文本上屏。
11. **语音文本不学习不落盘**：没有拼音配对信号，审计日志对
    voice/voice-edit 全跳过（2026-11-05 定案；原用户记忆层已随 2026-11-28
    续写撤除出清）；ASR 运行时缺失时语音整体禁用，纯拼音行为逐字节不变。
12. **前缀候选只在请求方声明时下发**（query `partial:true`，2026-11-26）：
    不声明的旧前端响应逐字节不变；声明时块也只插在词库区第 10 条之后，
    第 1 位与首页 10 条不因前缀块改变。
13. **词库词不剪**（候选不修剪，2026-12-04）：整串命中的词库词/学习词全量下发、
    排在组合层之前；候选质量的惩罚与相对阈值只作用于组合层；逐字块取法
    逐项不变，单字溢出只追加在列表末尾（§5/§6.2/§6.4）。

## 12. 语音输入（2026-11；2026-12-08 A24 触发键改双击左 Ctrl、win 侧恢复）

- **触发（A24，2026-12-08 主人拍板：改双击、同日实机改键右 Alt→左 Ctrl——
  Alt 系高冲突）**：`左Ctrl` **双击**（两次干净点按 ≤500ms
  窗，input.conf「语音双击毫秒」两端可调 0=禁开录；
  点按版 2026-11-02 上线、实机易误触改双击，两端同款同窗）→ `voice_start`；
  录音中单击左 Ctrl=结束（`voice_stop`）、**识别/整理/确认中单击不取消**
  （2026-12-21 win 定案、12-22 Linux 对齐：静音自动停后 processing 是说话
  间隙常态，误碰丢整段）、Esc 取消（确认中归编辑窗）。守卫沿「按下→单独
  抬起」款：按住期间碰别的键=组合（Ctrl 组合不受影响）
  且打断连击对；长按自动重复不刷新记账（Win32 repeatCount 首按=1，过滤须 `>1`）。
  仅在真正触发语音（第二击开录 / 录音识别中单击）时吞掉抬起事件（防应用对裸 Ctrl
  双击做响应），首击记账放行抬起保证单按左 Ctrl 成对不卡键。
  Linux 可配 `VoiceHotkey` 自定义触发键（A25 2026-12-10 缺省空=不启用，硬编码备用键同日撤除）；win 侧仅双击左 Ctrl
  （组合态点按放行不触发，语音只从空闲态开录；纯修饰键转发存在宿主差异，
  Shift 可达而 Ctrl 个别窗口零转发——备胎组合键同 Linux）。轮询：Linux 每 120ms、
  win 每 300ms `voice_poll`，`ready` 后上屏——**缺省直投（2026-12-24 主人
  拍板两端缺省反转）**；「语音编辑窗 = 1」
  （确认制可选，2026-12-22~23 曾两端现役）时识别整理完成 server 转
  Confirming 弹可编辑窗（Linux=GTK3 助手
  `lingxi-voice-editor`，文本 stdin 管道传入；win=_VoiceEditor 自绘窗），
  Enter=上屏/注入到当时前台（Linux 上屏到确认时刻焦点 IC，2026-12-22 对齐
  win 2026-12-21 定案——切窗守卫退役，见 FEATURES 语音输入行与
  AI_PLAN-WIN §6.6）。目标 IC 三级选取=焦点 IC→
  确认中每拍记录的目标 IC（foreach 身份核对=存活校验）→最近非编辑窗，
  **编辑窗自身 IC 一律排除**（它是 GTK 客户端、退场前占住 mostRecent，
  首版实机文本 commit 进已隐窗全无痕迹）。
- 2026-12-23 实机楔死修复轮（三症状同源：上屏落空/吞键打不了字/状态区卡
  「语」）：根因=**任何其他 IC 的 reset 无条件杀全局轮询定时器**（本 IC
  voice=false 时旧代码照样 cancelVoicePoll）——会话发起 IC 卡死 recording
  （吞键）、server 侧无人 poll 独走 ready 无人取件。修复四件：reset 全局
  链操作按「本 IC 是否会话发起方」门控；keyEvent 断链看门狗（5s 无 poll
  完成，按键即强制收场并放行本键——吞键路径恰好证明主线程活着）；server
  Ready 无人取件 8s 限期归 Idle（文本就地丢弃，generation 复查防误伤新
  会话）；addon 链路面包屑落 `~/.local/state/lingxi/voice-addon.log`
  （>256KiB 截断，取证点）。
- A29 状态 UI 对齐轮（2026-12-23 主人拍板，覆写 A28 时「状态 UI 本轮不动」）：
  胶囊形态对齐 win `_VoiceCapsule` 12-21 收敛版（voicePanel.js 重排——话筒钮
  +「正在听…」+波形+已讲计时+Esc 取消；整理=纯文字卡折行 ≤3 行自适应；
  完成即收无 ✓；错误 ✗ 红卡 2s）；**状态显示分工**：server `panel`（=
  voice_watch 订阅者非空；`LINGXI_VOICE_PANEL` 注入可覆盖）随 voice_start/
  stop/poll 下发——start/stop 携带使 addon 第一帧渲染前即拿到（无标志空
  窗），addon `updateVoicePanel` 据此门控——面板在线时会话态 preedit 全让
  给胶囊（文本框零提示，主人拍板「直接语音胶囊就够了」；addon 本地拒绝类
  提示 force 直显例外），面板缺席才 preedit 兜底（win「胶囊缺席才回退候
  选窗浮标」同款）。
- **实时胶囊（V1.4，V1.2 面板重做）**：录音期间 reader 线程逐块（~64ms）算 RMS 广播
  `{"type":"level"}`；`lingxi-voice-partial` 线程每 ≥`LINGXI_VOICE_PARTIAL_MS`
  （默认 2200，0=关）对累积 PCM 快照跑一次常驻 whisper-server（:9081）增量转写，广播
  `{"type":"partial"}` 并写入状态（`voice_poll` 响应含 `partial` 字段——
  2026-12-22 起 addon 录音态不再拼进 preedit（只留状态），整理态胶囊打字机仍消费）。
  kimpanel 扩展的悬浮胶囊（`patches/voicePanel.js`）
  通过 `voice_watch` 长连接订阅事件流（phase/level/partial/final/error/idle，
  注册时补发状态快照，30s 心跳），渲染状态胶囊（波形跳动/三点指示 +
  打字机文字 + 整理版原地刷新）；
  `main.rs` 对该 op 拦截连接进入推送循环，`Inner.watchers`（std mpsc）扇出，
  send 失败即剔除。注意锁纪律：**不得在持有 `inner` 锁时调用 `broadcast`**
  （同线程重入死锁，poll 已踩过）。
- **录音**：server 用 `setsid parec`（回退 `arecord`）录 16kHz 单声道 s16le；
  `setsid` 让录音进程成为独立进程组，停止时整组结束，避免 shell 孙进程卡住
  reader。最长 `LINGXI_VOICE_MAX_MS`（默认 180s，封顶 230s）看门狗；全零/近似
  静音 PCM 直接报“麦克风没有采集到声音”。
- **ASR**：常驻 whisper-server（:9081，multipart POST /inference；服务不可达/
  超时 → 云端识别链 cloud-asr.conf。whisper-cli 兜底 2026-11-15 退役、CPU
  whisper 2026-11-22 移除，本地仅此一级）；文本清洗去时间戳/`[BLANK_AUDIO]`/
  中文间空格；短录音常见静音幻觉（“谢谢观看”等）直接丢弃。
- **整理**：`POST /v1/chat/completions`（同一个 llama-server），temperature=0，
  提示词删口头语/补标点/简体/纠同音字/不增删；V1.2 起（参考 Typeless）加
  自我纠正只留最终说法、口述步骤结构化为分行列表、中英混合保留英文原文；
  输出做长度（去换行 1/4～2 倍+30 字）、CJK 比例、拒绝语校验，
  不合格回退 ASR 原文。
- **状态**：`Idle → Recording → Processing → (Confirming) → Ready/Error →（poll 取走）Idle`
  （Confirming=编辑窗确认制，**2026-12-24 起可选**——conf「语音编辑窗 = 1」
  才转入，缺省直投；2026-12-22 引入时曾缺省；`voice_confirm` 改后文本→Ready、
  `voice_cancel`→Idle、助手异常退出→Error「编辑窗已关闭，未上屏」；
  直投路径或 F9 改写会话跳过 Confirming 直达 Ready）；
  `cancel` 用 generation 使在途结果失效；失焦取消录音（识别中+编辑窗开时
  会话存活，结果照常转 Confirming）。
- **数据**：临时 WAV 全程内存直传（`LINGXI_VOICE_KEEP_WAV=1` 排障时才落
  `$TMPDIR`）；编辑窗文本走 stdin 管道只过内存；
  运行时/模型/清单在 `~/.local/share/lingxi/voice/`（`cuda/` CUDA 版=唯一
  本地形态（CPU 能力 2026-11-22 移除）、`models/`、`src/` 源码缓存、
  `voice.json` 模型清单）。
- **GPU**：本机 4060 Ti 16GB；现役 4B-Q4+MTP（@:8080，~3.1GiB）+ CUDA whisper
  large-turbo 峰值，整卡 ~3.5GiB，余量充足（35B 时代曾 ~13.4GiB，历史见
  [VOICE.md](VOICE.md) §2.1）。4B 启动器 `scripts/start-llama-ab.sh`（桌面开关 +
  gpu-gate 门槛）。
- **测试**：`server/src/voice.rs` 单测用假录音/假 ASR/假 LLM（含 RMS/事件流/
  中途接入快照）；E2E 用假 ASR + 随机 PCM 跑触发键（VoiceHotkey=Alt+Space）→partial→watch→上屏→
  日志→Esc 取消；详细见 [VOICE.md](VOICE.md)。

## 13. 已知限制

- 无整串真词命中的纯组合 / partial 尾场景仍会出现由单字拼出的低概率组合（现已按
  certain / ext1 / phantom 三档硬分，且整串真词命中在场时拼字组合已整体不装配、
  仅保留 A17 联想边，2026-12-07 A15 补强）；彻底消除无真词场景下的纯组合噪声
  属于打分模型改动（见 ROADMAP）。
- `xi'an` 撇号分音节已支持（2026-11-07 R9，两侧实现不同源：Linux 组合态撇号
  进 buffer 当强制切分提示/`walk_entry` 同源内核，win `prepare` 落音节墙/
  词可跨墙）；学习键两侧统一保撇号独立键（2026-12-09 拍板，ROADMAP #9）；模糊音已支持（R9/#12：两侧同机制 `input.conf` `模糊音 =` 指令
  按对启用默认关，Linux 默认 `~/.config/lingxi/input.conf`；win
  `core/src/fuzzy.rs` 11 组开关）；双拼仅 win 已收
  （`core/src/shuangpin.rs` 小鹤/自然码/微软，`input.conf` 热重载；双拼下
  首字母缩写补位不可用=Rime 同款，微软双拼 ing 在分号键，前端组合态放行）。
- 每页 10 条、组合层上限 50 条是常量；未做 UI 配置。
- 词典路径支持 `LINGXI_DICT_DIR` 环境变量覆盖（XDG 兜底），不再写死 `/home/dw`；
  学习文件已 XDG 化到 `~/.local/state/lingxi/`（2026-11-05；迁移标记文件已于
  2026-11-22 精简轮清除），换机不依赖仓库路径。
- GNOME 50 会话内不能重载扩展 JS；kimpanel 补丁/行带改动需注销重登。
- classicui 下没有语音悬浮胶囊/顶栏指示器（AI 行带已随 2026-11-28 A14 撤除）；只有 kimpanel 扩展激活时才有。
- 登录时 fcitx5 可能早于 Xwayland，XIM 首次打开失败；GTK/Qt 走 IM 模块通常不受影响。
- 语音非流式：按结束才开始 ASR；CUDA large-v3-turbo 5s 语音从按结束到上屏约
  1.5–3s（ASR ~0.8s + 整理 ~0.6s）；单次转写走常驻 whisper-server
  （:9081，实测 0.13s），服务挂掉/未启动转写落云端识别链（CLI 兜底层已于
  2026-11-15 退役；CPU whisper 能力 2026-11-22 移除）。
- 显存随 llama 模型变化：现役 4B-Q4（~3.1GiB）+ CUDA whisper large-turbo
  整卡 ~3.5GiB；换更大 llama（35B 形态曾 ~13.4GiB）whisper 放不下显存时，
  语音自动落云端识别链。
- 语音默认用系统默认输入设备；本机 USB Newmine 曾录到全零，需
  `LINGXI_VOICE_RECORD_DEVICE` 指定或排除硬件静音。

更完整的待办与优先级见 [ROADMAP.md](ROADMAP.md)。
