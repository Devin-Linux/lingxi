use crate::dict::Dictionary;
use crate::shuangpin::Scheme;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct Candidate {
    pub text: String,
    pub comment: Option<String>,
}

/// S1 片段级重排: explain() 返回的切分片段——词文本（由调用方按字节区间
/// 从候选文本切片）+ 该词覆盖的音节序号区间 [syl_start, syl_end)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplainSpan {
    /// 词文本在候选文本中的字节区间（词边界，切片安全）
    pub byte_start: usize,
    pub byte_end: usize,
    pub syl_start: usize,
    pub syl_end: usize,
}

/// 候选生成引擎：音节切分构图 + 词库匹配 + beam search。
/// 打分：单语言模型，路径分 = Σ [ln(词重+1) - ln(语料总权重)]。
/// 分母是全部词条权重之和（语料规模），不是条目数——权重是语料计数
/// （如 是=1799848 > 条目总数 657k），用条目数当分母会算出"概率">1，
/// 高频单字组合的对数和就能压过词语（交接文档 Bug 2 的真正根源）。
/// 概率都 <1 后，多切一个词就多乘一个 P<1，路径越长分越低，
/// 无需再按音节数归一。
pub struct Engine {
    dict: Dictionary,
    /// 单字索引（「候选不修剪」，FEATURES §2.1/A15）：音节 → 该音节全部单字
    /// 条目，按分降序。逐字确认的单字区从这里全量取（不再受 beam 剪枝）；
    /// 构造期从词库建一次，查询期零扫描。
    singles: HashMap<&'static str, Vec<SingleChar>>,
    ln_corpus: f64,
    /// M4 个人学习覆盖层。整体替换（Arc 换指针），绝不累积泄漏——
    /// 系统词库的 Box::leak 设计只适用于进程期一次性加载；
    /// 学习条目随使用增长，必须可随时整体丢弃重建。
    learned: RwLock<Arc<LearnedDict>>,
    /// §3.3 候选质量（构造期定死；`with_quality` 供测试覆盖）
    quality: QualityConfig,
    /// R9 输入配置（双拼方案 + 模糊音）。热更新：RwLock 换标量。
    input: RwLock<InputCfg>,
}

/// R9 输入配置：双拼方案 + 模糊音组（server 启动装配 / Query 臂热重载）。
/// A19 起含 f64 门槛字段，只能 PartialEq。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputCfg {
    pub scheme: Scheme,
    pub fuzzy: crate::fuzzy::Fuzzy,
    /// 语音多行提交（2026-11-22，缺省开）：语音/语音改写上屏保留整理输出
    /// 分行（addon 摊开逐段提交，40ms/段独立成帧；同帧多笔提交实测只有
    /// 最后一笔落到应用）。应用不认换行符提交时自动退化为行拼接，内容
    /// 仍完整；写 0 退回压平单行。随 input.conf 热重载，经 voice_poll 下发。
    pub voice_multiline: bool,
    /// A19 句尾联想（2026-12-06，缺省关）：上屏后候选窗出下一个词（词库
    /// 成组词+个人邻接对，数据驱动；分号/数字续选链式）。11-22 的 LLM 生成
    /// 版实机判鸡肋撤除（011ac1c），本版按搜狗「词语联想」数据驱动模式重做。
    /// addon 经 query 响应的 assoc_tail 标志感知开关（每次查询刷新，热重载
    /// 即生效）。
    pub assoc_tail: bool,
    /// A22 联想 LLM 筛选（2026-12-06，主人拍板「词库出词、大模型筛选」，
    /// 缺省关）：assoc_next 合并池扩到 8 条，:8080 在线时 LLM 按会话上文
    /// 挑 3 个最衔接的（A9 同款纪律——只从候选挑、绝不生成）。两阶段：
    /// 联想窗先出数据序（不空窗），筛选就绪后原窗替换。
    pub assoc_llm_filter: bool,
    /// A23 语音整理深度（2026-12-06，主人拍板「短口语不用整理、说正事
    /// 自动深整理」）：Auto=按长度自动（<阈值轻整理=现行为，≥阈值深整理
    /// =去叹词+正式书面+条理化，内容保真有 sanitize 长度守门），Light=
    /// 恒轻，Deep=恒深。
    pub voice_organize_depth: OrganizeDepth,
    /// A23 深整触发字数阈值（Auto 态用；转写字数 ≥ 此值走深整，缺省 40）。
    pub voice_deep_min_chars: u32,
    /// A19 降噪门槛（2026-12-07，主人实机拍板「联想过于活跃」）：句尾联想
    /// 词库成组词参与门槛——词条 weight < 此值不进联想池，缺省 5 万只留
    /// 成语/俗语级强搭配（生日快乐 58750 过、生日蛋糕 2 万拦）。个人两层
    /// 不受影响（个人邻接对走 learn 层、学习词条 f64::MAX 旁路）；A17
    /// 中途联想门槛恒 1 万不变（ASSOC_MIN_WEIGHT）。
    pub assoc_dict_min_weight: f64,
    /// A19 降噪二（2026-12-07，主人拍板「单字不弹」）：上屏词字数 <
    /// 此值不弹联想窗（只拦弹窗下发，个人对挖掘/学习照常）——打字流
    /// 最高频 commit 是单字（的/了/是），其联想是纯频率噪声（实测样本
    /// 弹出率 95%→40%）。缺省 2；写 1 = 恢复「任何词都弹」。
    pub assoc_min_popup_len: u32,
    /// 静音自动停档位（2026-12-22 两端对齐轮，缺省 2000=win 同款）：说话
    /// 之后的连续静音达此时长自动结束录音进入识别。0=关。env
    /// LINGXI_VOICE_SILENCE_STOP_MS 显式设置优先于本值（win 拉起注入
    /// 2000 不受影响）。开口须累计 ≥150ms 才武装判停（voice.rs VAD）。
    pub voice_silence_stop_ms: u64,
    /// 语音上屏编辑窗确认制（2026-12-22 两端对齐引入；**2026-12-24 主人
    /// 拍板缺省反转：缺省关=识别整理完直接上屏**——编辑窗是调试期工具，
    /// 功能成熟后日常直投，确认制转可选）：conf 显式写「语音编辑窗 = 1」
    /// 开回（win 侧另有配置编辑器「语音」页开关写同一把钥匙）。开=识别
    /// 完成弹可编辑窗，Enter=上屏到当时前台，Esc=取消。经 voice_poll 的
    /// editor 字段下发 addon，随 input.conf 热重载。
    pub voice_editor: bool,
    /// 本地 ASR 开关（2026-12-22，缺省开）：0 = 转写跳过本地 whisper
    /// server 直走云端识别链（cloud-asr.conf），不用停 whisper-server
    /// 进程。env LINGXI_VOICE_ASR_SERVER_URL 配置仍在（开关只是跳过）。
    pub voice_local_asr: bool,
}

/// A23 语音整理深度三态。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum OrganizeDepth {
    #[default]
    Auto,
    Light,
    Deep,
}

impl OrganizeDepth {
    pub fn parse(s: &str) -> Option<OrganizeDepth> {
        match s.trim().to_lowercase().as_str() {
            "auto" | "自动" | "" => Some(OrganizeDepth::Auto),
            "light" | "轻" => Some(OrganizeDepth::Light),
            "deep" | "深" => Some(OrganizeDepth::Deep),
            _ => None,
        }
    }
}

impl Default for InputCfg {
    fn default() -> Self {
        InputCfg {
            scheme: Scheme::QuanPin,
            fuzzy: crate::fuzzy::Fuzzy::off(),
            voice_multiline: true,
            assoc_tail: false,
            assoc_llm_filter: false,
            voice_organize_depth: OrganizeDepth::Auto,
            voice_deep_min_chars: 40,
            assoc_dict_min_weight: 50_000.0,
            assoc_min_popup_len: 2,
            voice_silence_stop_ms: 2_000,
            voice_editor: false,
            voice_local_asr: true,
        }
    }
}

/// R9 输入预备产物：去撇号 flat 串 + 撇号墙（音节强制切分点，坐标同
/// flat）。词可跨墙（西安跨 xi|an），墙只是音节墙。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prepared {
    pub flat: String,
    pub walls: Vec<usize>,
    /// 原始键串对齐边界表（前缀候选用，2026-11-26）：`(flat 末位, raw 末位)`。
    /// 全拼 = 每个字母之后一条（raw 末位跳过紧随的撇号）；双拼 = 每个完整
    /// 两键组一条（见 `shuangpin::decode_bounds`）。前端按 raw 末位切出
    /// "已消耗/剩余"两段原始键串，不自己解码。
    pub bounds: Vec<(usize, usize)>,
}

/// 前缀候选（逐字/分词确认，2026-11-26）：只覆盖输入**前部**若干音节的候选。
/// 选中后不结束组合——已选文本先固定，剩余拼音继续查询；全部选完一次性
/// 上屏时以完整 (拼音, 文本) 进学习，下次整词可达。
/// `raw_len` = 消耗的原始输入字符数（调用方据此切剩余键串）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefixCandidate {
    pub text: String,
    pub raw_len: usize,
}

/// 一条学习词条（持有 String，与词库的 &'static 借用条目刻意不同）。
#[derive(Clone, Debug)]
pub struct LearnedEntry {
    pub word: String,
    /// 空格分隔音节串（由 input 经 segment 得出）
    pub py: String,
    pub py_joined: String,
    /// ln(有效权重+1)，写入期预计算
    pub score: f64,
    pub n_syl: usize,
    pub last_syl_len: usize,
}

/// 单字索引条目。`word` 对词库条目借用、对学习层单字持有（学习层整体替换，
/// 不能 leak）。
#[derive(Clone)]
struct SingleChar {
    word: Cow<'static, str>,
    /// 有效分：词库 = ln(weight + 1)；学习层 = ln(原权重 + 次数×单元 + 1)
    score: f64,
    /// 有字频（词库权重 > 0，或进了学习层）。逐字区溢出只收有字频的字。
    has_weight: bool,
}

/// 学习覆盖层：按首音节索引，结构与 Dictionary 对齐。
#[derive(Default)]
pub struct LearnedDict {
    by_first: HashMap<String, Vec<LearnedEntry>>,
    pub total: usize,
}

/// A17 长词前缀联想参数（2026-12-06，不受 LINGXI_CAND_QUALITY 开关控制）。
/// - `ASSOC_PENALTY`：每缺失一个完整音节的 nat 惩罚。定值依据：诗句场景
///   （zuokantianwai 缺 4 音节）联想句须压过逐字烂组合，但不越过词库层
///   精确命中——后者由分层结构性保证（联想边 partial=true 恒进组合层），
///   惩罚只决定组合层内排序；短输入（ni 缺 2 音节）由「惩罚+组合层相对
///   截尾 10 nat」合力压出首屏（打长了才联想）。
/// - `ASSOC_TOPK`：每次查询最多注入的联想边数（常量级，不参与 top-64 边剪枝）。
/// - `ASSOC_MIN_WEIGHT`：词库词条参与联想的权重门槛——联想池只收 ≥1 万
///   权重词条，weight=100 抓取层碎片不得经联想涌入候选窗；学习层不限
///   （个人化恒参与）。A17 中途联想（assoc_edges）恒用此值；A19 句尾
///   联想（assoc_after）2026-12-07 起 conf 可调（降噪缺省 5 万，
///   InputCfg::assoc_dict_min_weight）。
pub const ASSOC_PENALTY: f64 = 3.0;
pub const ASSOC_TOPK: usize = 16;
pub const ASSOC_MIN_WEIGHT: f64 = 10000.0;

/// §3.3 候选质量配置（构造期读 env 一次定死，查询热路径零开销；
/// 测试用 `with_quality` 显式覆盖，避免进程级 env 竞态）。
/// - `on=false`（env `LINGXI_CAND_QUALITY=0`）整体回滚纯概率排序；
/// - `single_penalty`：每个单字边扣减的对数分（nat）——"是+佳能"这类
///   高频单字×词组合压过真词的解（ROADMAP §3.3 方案 B）；
/// - `rel_threshold`：相对 top1 的丢弃阈值（nat），只清尾部低分垃圾
///   （方案 A）；仅在结果中存在词边路径时启用，生僻名等纯单字输入
///   绝不截空。
#[derive(Clone, Copy, Debug)]
pub struct QualityConfig {
    pub on: bool,
    pub single_penalty: f64,
    pub rel_threshold: f64,
}

impl QualityConfig {
    /// 缺省参数（2026-11-05 真实词库取数定值，见 history/TECH-3.3-CANDQUALITY.md，git 历史）：
    /// - 惩罚只落在 n_single≥2 的路径；实测最紧的真词反超 case（是+加 vs
    ///   十佳）只差 0.04 nat，2α=3.0 nat 的下沉把双单字 junk 压到词路径之后；
    /// - 阈值 10.0 nat：合法次名与 top1 的最大实测间隔 ~7 nat（keyi/xianzai），
    ///   junk 长尾起步 ~11.6 nat（nvedai 虐带，惩罚后），两侧余量 ≥2.6。
    pub const SINGLE_PENALTY: f64 = 1.5;
    pub const REL_THRESHOLD: f64 = 10.0;

    pub fn from_env() -> Self {
        let on = std::env::var("LINGXI_CAND_QUALITY")
            .map(|v| v != "0")
            .unwrap_or(true);
        QualityConfig {
            on,
            single_penalty: Self::SINGLE_PENALTY,
            rel_threshold: Self::REL_THRESHOLD,
        }
    }
}

impl Default for QualityConfig {
    fn default() -> Self {
        QualityConfig {
            on: true,
            single_penalty: Self::SINGLE_PENALTY,
            rel_threshold: Self::REL_THRESHOLD,
        }
    }
}

/// §3.3: 一条 beam 路径的完整档案（诊断输出与质量过滤共用）。
/// `score` 为排序分：原始路径分 Σ[ln(词重+1)−ln(语料总权重)] 减去
/// 单字边惩罚（质量关闭时与原始分一致）。
#[derive(Clone, Debug)]
pub struct PathScore {
    pub text: String,
    pub score: f64,
    /// 单字边数（n_syl==1 的边；含部分匹配单字）
    pub n_single: usize,
    /// 词边数（n_syl≥2 的词库/学习词条）
    pub n_words: usize,
    /// 词库层（整串命中的单条精确边；候选不修剪——永不被剪、排在组合之前）。
    /// 质量关时不分层，恒为 false。
    pub dict_tier: bool,
    /// 逐边明细：仅诊断模式（detail=true）填充，生产查询为空省拷贝
    pub edges: Vec<PathEdge>,
}

/// §3.3: 单边明细（诊断展示）。`weight` 为词条权重原值（学习条目为
/// 有效权重=词库原权重+count×unit）；`partial` = 末音节部分匹配（边打边出）；
/// `assoc` = A17 前缀联想边（词条比输入多出完整音节）。
#[derive(Clone, Debug)]
pub struct PathEdge {
    pub word: String,
    pub weight: f64,
    pub n_syl: usize,
    pub partial: bool,
    pub learned: bool,
    pub assoc: bool,
}

/// beam 的单条状态：文本 + 排序分 + 边构成 +（诊断模式）边明细。
#[derive(Clone)]
struct PathState {
    text: String,
    score: f64,
    n_single: u16,
    n_words: u16,
    /// 任一边是部分匹配（边打边出的补全）——词库层判定用：词库层只认
    /// 精确边，补全留在组合层保持分数序（见 assemble_tiers）
    partial: bool,
    /// A17 联想边条数（仅整串起点注入的长词/整句联想）——「真词命中在场
    /// 时组合层只留联想」的豁免判定用（拼字组合可弃，联想不可弃）
    n_assoc: u16,
    edges: Vec<PathEdge>,
}

impl LearnedDict {
    pub fn is_empty(&self) -> bool {
        self.total == 0
    }
}

/// 有效权重公式（M4 决策点2）：
///   learned = 词库原权重(无则 0) + count × unit
/// count 由 server 侧学习器维护（上限 30），unit 来自 LINGXI_LEARN_UNIT。
impl Engine {
    pub fn load<P: AsRef<Path>>(dir: P, order: &[&str]) -> Result<(Engine, u128), String> {
        let t0 = Instant::now();
        let (dict, _) = Dictionary::load_dir(dir, order)?;
        let load_ms = t0.elapsed().as_millis();
        if dict.total == 0 {
            return Err("词库为空: 没有加载到任何词条".to_string());
        }
        let ln_corpus = (dict.weight_sum + 1.0).ln();
        Ok((
            Engine {
                singles: index_singles(&dict),
                dict,
                ln_corpus,
                learned: RwLock::new(Arc::new(LearnedDict::default())),
                quality: QualityConfig::from_env(),
                input: RwLock::new(InputCfg::default()),
            },
            load_ms,
        ))
    }

    pub fn total(&self) -> usize {
        self.dict.total
    }

    /// 语料总权重（learn-status 展示用；学习权重不并入分母，见 set_learned 注）。
    pub fn weight_sum(&self) -> f64 {
        self.dict.weight_sum
    }

    /// 词库原权重：精确匹配 (词, 音节串)。学习公式里的"词库原权重"。
    pub fn dict_weight(&self, word: &str, py: &str) -> Option<f64> {
        let first = py.split(' ').next()?;
        self.dict
            .by_first
            .get(first)?
            .iter()
            .find(|e| e.word == word && e.py == py)
            .map(|e| e.weight)
    }

    /// 整体替换学习覆盖层（热更新：调用后下一次 query 立即生效，无 IO 无锁等待）。
    /// items: (词, 空格分隔音节, 次数)。分母 ln_corpus 不含学习权重——
    /// 学习是个人信号，不应稀释全语料概率尺度；且 30×10^5 相对语料总量(~10^9)
    /// 占比 <1%，对未学习输入的排序影响可忽略（E2E"不误伤"钉住）。
    pub fn set_learned(&self, items: &[(String, String, u32)], unit: f64) {
        let mut by_first: HashMap<String, Vec<LearnedEntry>> = HashMap::new();
        let mut total = 0usize;
        for (text, py, count) in items {
            if text.is_empty() || py.is_empty() || *count == 0 {
                continue;
            }
            let base = self.dict_weight(text, py).unwrap_or(0.0);
            let weight = base + (*count as f64) * unit;
            let mut n_syl = 0usize;
            let mut last_syl_len = 0usize;
            for s in py.split(' ') {
                last_syl_len = s.len();
                n_syl += 1;
            }
            let first = py.split(' ').next().unwrap().to_string();
            let entry = LearnedEntry {
                word: text.clone(),
                py_joined: py.replace(' ', ""),
                score: (weight + 1.0).ln(),
                py: py.clone(),
                n_syl,
                last_syl_len,
            };
            let bucket = by_first.entry(first).or_default();
            if bucket.iter().any(|e| e.word == *text && e.py == *py) {
                continue; // 幂等：同 (词,音节) 只留一条
            }
            bucket.push(entry);
            total += 1;
        }
        *self.learned.write().unwrap() = Arc::new(LearnedDict { by_first, total });
    }

    /// 由现成词库构造（嵌入/测试场景；常规加载走 load）。
    /// 测试构造不读 env（进程全局，测试并行会互相污染），默认全开；
    /// 需要钉死行为时用 `with_quality`。
    pub fn from_dict(dict: Dictionary) -> Engine {
        let singles = index_singles(&dict);
        let ln_corpus = (dict.weight_sum + 1.0).ln();
        Engine {
            singles,
            dict,
            ln_corpus,
            learned: RwLock::new(Arc::new(LearnedDict::default())),
            quality: QualityConfig::default(),
            input: RwLock::new(InputCfg::default()),
        }
    }

    /// R9: 输入配置热更新（scheme/fuzzy 纯标量，µs 级换指针；调用后下一
    /// 次 query 立即生效）。测试显式设置，避免进程级配置竞态。
    pub fn set_input(&self, cfg: InputCfg) {
        *self.input.write().unwrap() = cfg;
    }

    /// R9: 当前输入配置快照。
    pub fn input(&self) -> InputCfg {
        *self.input.read().unwrap()
    }

    /// §3.3: 覆盖候选质量配置（测试/诊断用，构造后一次）。
    pub fn with_quality(mut self, q: QualityConfig) -> Engine {
        self.quality = q;
        self
    }

    /// §3.3: 当前质量配置（诊断输出展示用）。
    pub fn quality(&self) -> QualityConfig {
        self.quality
    }

    /// N3: 词库只读访问（server 侧 postfix 先检后纠门构建词面集合用；
    /// 不暴露可变接口，词库仍按进程单例零拷贝借用）。
    pub fn dict(&self) -> &Dictionary {
        &self.dict
    }

    /// R9: 输入预备（清洗 → 双拼解码 / 全拼直通）。
    /// - 清洗：小写、ü→v、只留 [a-z']（mspy 另留 ';'——微软双拼 ing 在分号键）；
    /// - 全拼：`'` 逐个落墙；双拼：`'` 为组分隔，解码失败 → 空 flat（空候选，
    ///   严格语义同 Rime）；
    /// - `normalize` 语义刻意不变：学习/增强缓存键继续剥离撇号。
    pub fn prepare(&self, raw: &str) -> Prepared {
        let cfg = self.input();
        let scheme = cfg.scheme;
        let mut cleaned = String::with_capacity(raw.len());
        for c in raw.chars().flat_map(|c| c.to_lowercase()) {
            let c = if c == 'ü' { 'v' } else { c };
            if c.is_ascii_lowercase() || c == '\'' || scheme.extra_key() == Some(c) {
                cleaned.push(c);
            }
        }
        match scheme {
            Scheme::QuanPin => {
                let mut flat = String::with_capacity(cleaned.len());
                let mut walls = Vec::new();
                let mut bounds = Vec::new();
                let cb = cleaned.as_bytes();
                let mut i = 0usize;
                while i < cb.len() {
                    if cb[i] == b'\'' {
                        walls.push(flat.len());
                        i += 1;
                        continue;
                    }
                    flat.push(cb[i] as char);
                    i += 1;
                    // 边界落在该字母之后、且跳过紧随其后的撇号：选中前缀候选
                    // 后剩余键串不以悬空撇号开头（xi'an 选「西」剩 an）。
                    // 跳过的撇号照常落墙（下面的 continue 分段走不到它们）
                    while i < cb.len() && cb[i] == b'\'' {
                        walls.push(flat.len());
                        i += 1;
                    }
                    bounds.push((flat.len(), i));
                }
                walls.dedup();
                Prepared { flat, walls, bounds }
            }
            s => crate::shuangpin::decode_bounds(&cleaned, s)
                .map(|(flat, walls, bounds)| Prepared { flat, walls, bounds })
                .unwrap_or_default(),
        }
    }

    /// R9: 学习键——把任意输入规范为「全拼 + 撇号分段」规范串：
    /// "xi'an"→"xi'an"、"xi'aj"(小鹤)→"xi'an"、"nihk"(小鹤)→"nihao"。
    /// 撇号分段中任一段不可完整切分 → None（学习门槛，规格同旧 observe）。
    /// 段间撇号让 entries_of 重导出正确的分词拼音（西安="xi an" 而非 "xian"）。
    pub fn canonical_input(&self, raw: &str) -> Option<String> {
        let p = self.prepare(raw);
        if p.flat.is_empty() {
            return None;
        }
        let mut out = String::with_capacity(p.flat.len() + p.walls.len());
        let mut walls = p.walls.iter().copied().peekable();
        for (i, c) in p.flat.char_indices() {
            if walls.peek() == Some(&(i)) {
                out.push('\'');
                walls.next();
            }
            out.push(c);
        }
        if walls.peek() == Some(&p.flat.len()) {
            out.push('\'');
        }
        for part in out.split('\'') {
            if crate::syllables::segment(part).is_none() {
                return None;
            }
        }
        Some(out)
    }

    pub fn query(&self, input: &str, limit: usize) -> Vec<Candidate> {
        let p = self.prepare(input);
        self.query_prepared(&p, limit)
    }

    /// R9: 预备后的查询（protocol Query 臂与增强层/重排共用同一 prepared，
    /// 双拼下增强提示拼音与重排切分才与词库匹配路径一致）。
    pub fn query_prepared(&self, p: &Prepared, limit: usize) -> Vec<Candidate> {
        if p.flat.is_empty() {
            return vec![];
        }
        let (mut dp, segs) = self.beam(&p.flat, &p.walls, false);
        let (dict, combos) = self.assemble_tiers_candidates(&mut dp, &segs, p, limit);
        dict.into_iter().chain(combos).collect()
    }

    /// 整串候选 + 前缀候选（逐字/分词确认，2026-11-26）+ 单字溢出
    /// （「候选不修剪」，2026-12-03）。一次 beam 两份产物——前缀块复用 dp 的
    /// 中间切点，零额外搜索。整串候选与 `query_prepared` 逐项一致（协议层只在
    /// 请求方声明支持时才下发前缀候选：旧前端把前缀候选当整串候选选会丢掉
    /// 剩余拼音）。返回 `(词库层, 组合层, 块, 溢出)`：2026-12-07 起两层**分开
    /// 返回**——词库整串命中在场时协议层把组合层垫到前缀块之后（主人拍板
    /// 「暖水平不该出现」：真词在场时拼字组合不上首页），词库层为空（partial
    /// 尾纯组合输入）时协议层按旧布局拼回、逐项一致；溢出（首音节其余有字频
    /// 的单字）追加在整个列表末尾。
    pub fn query_parts(
        &self,
        p: &Prepared,
        limit: usize,
    ) -> (
        Vec<Candidate>,
        Vec<Candidate>,
        Vec<PrefixCandidate>,
        Vec<PrefixCandidate>,
    ) {
        if p.flat.is_empty() {
            return (vec![], vec![], vec![], vec![]);
        }
        let (mut dp, segs) = self.beam(&p.flat, &p.walls, false);
        // 先装配整串（内部把 dp[len] 取走），再从中间切点取前缀候选——
        // 前缀候选只读 b<len 的切点，dp[len] 被取空不影响它
        let (dict, combos) = self.assemble_tiers_candidates(&mut dp, &segs, p, limit);
        let (block, overflow) = self.prefix_parts(&dp, p);
        (dict, combos, block, overflow)
    }

    /// 「候选不修剪」：词库层（整串命中的词库词/学习词）全收——不受 `limit`
    /// 约束、排在最前；组合层填到 `limit` 为止。两层分开返回（`query_parts`
    /// 协议层按词库命中决定组合层布局；`query_prepared` 按序拼回，与旧合并
    /// 版逐项一致）。
    fn assemble_tiers_candidates(
        &self,
        dp: &mut [Vec<PathState>],
        segs: &[bool],
        p: &Prepared,
        limit: usize,
    ) -> (Vec<Candidate>, Vec<Candidate>) {
        let (dict_tier, combos) = self.assemble_tiers(dp, segs, &p.flat, limit * 3);
        let mut out: Vec<Candidate> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        // 边打边出的 cut 回退会把 dp[0] 的空路径带给"纯前缀"输入（如 s/sh——
        // 不是音节、但有以其为前缀的音节），P3 候选池扩到 40 后浮出为空串候选
        // （空格选它会静默上屏空文本）。在此统一过滤。
        let mut push = |path: PathState, out: &mut Vec<Candidate>| {
            if !path.text.is_empty() && seen.insert(path.text.clone()) {
                out.push(Candidate { text: path.text, comment: None });
            }
        };
        for path in dict_tier {
            push(path, &mut out);
        }
        let dict_len = out.len();
        for path in combos {
            if out.len() >= limit {
                break;
            }
            push(path, &mut out);
        }
        // P3-B1: 全拼结果不足一页 → 首字母缩写补位（sj → 实践/时间…），
        // 恒排在全拼候选之后；全拼充足时零开销。
        // R9/#9（master 侧意图，2026-11-20 复核移植）：显式撇号分音节的输入
        // （xi'an）音节边界已由用户给定，首字母缩写补位无意义，跳过——win
        // 表现为 walls 非空（撇号在 prepare 里剥成墙，flat 不含撇号，故守卫
        // 放调用点按 walls 判，与 master 的 norm.contains('\'') 等价）。
        if out.len() < limit && p.walls.is_empty() {
            let learned = Arc::clone(&self.learned.read().unwrap());
            self.fill_abbrev(&p.flat, limit, &mut out, &learned);
        }
        let combos = out.split_off(dict_len);
        (out, combos)
    }

    /// 前缀候选（逐字/分词确认）分两段返回（「候选不修剪」，2026-12-03）：
    /// `(块, 溢出)`。只在 `p.bounds` 的对齐边界上取，块内顺序：
    /// 1. 首音节各切法的单字，最长切法在前（主组一页 10 条），短切法备选组
    ///    跟随；2. 主首音节之后的纯词前缀（北京/中国），按组内最优分数降序
    ///    （最可能成词的前缀最先被看到）。
    /// **块**照旧取自 `dp` 的中间位 beam 幸存路径，与 2026-11-26 落地时逐项
    /// 一致。**溢出**取自词库单字索引——各切法其余**有字频**的单字（从前被
    /// BEAM/边剪枝挡在池外、结构性翻不到，原 ROADMAP #19），协议层追加在
    /// 列表末尾，翻得到；字频为 0 的生僻字不进溢出——单独输入该音节时随
    /// 词库层全量给出。
    /// 块为什么不直接取索引前 10（2026-12-04 实测否决）：beam 幸存是一道
    /// 天然的「常用度」过滤——主音节组的生僻字（ninihao 的 nin：㤛䋻䚾…，
    /// 字频个位数）排不进幸存者；换成索引前 10 它们就占满主组，把备选切法
    /// 的常用字（你 尼 泥 逆）和纯词前缀（妮妮 / 北京）从第 2 页挤到第 3 页。
    /// 跨组同文本去重；不经 §3.3 质量过滤（那是整串池的排序规则，前缀候选
    /// 自成一段）。
    fn prefix_parts(
        &self,
        dp: &[Vec<PathState>],
        p: &Prepared,
    ) -> (Vec<PrefixCandidate>, Vec<PrefixCandidate>) {
        /// 主首音节组的条数上限（恰好一页）
        const FIRST_CAP: usize = 10;
        /// 首音节其它切法（xi/xia 相对 xiang）的组数与条数上限
        const ALT_GROUPS: usize = 2;
        const ALT_CAP: usize = 4;
        /// 主首音节之后的"纯词前缀"组数与条数上限
        const WORD_GROUPS: usize = 2;
        const WORD_CAP: usize = 5;
        let len = p.flat.len();
        let fuzzy = self.input().fuzzy;
        let mut block: Vec<PrefixCandidate> = Vec::new();
        let mut overflow: Vec<PrefixCandidate> = Vec::new();
        // 单音节输入（最长切法即整串）：没有"剩余拼音"可言，不出前缀候选——
        // 短切法（xian 的 xi）在整串池里本就有 西安 这类组合可达。撇号分音节
        // 的 xi'an 不算单音节（墙把整串切开了）。
        if fuzzy.is_syllable_compat(&p.flat) && !crate::dict::wall_in(&p.walls, 0, len) {
            return (block, overflow);
        }
        // 取一组：states 已按分数降序；跨组同文本去重。`word_group=false`
        // 只收单词条边（首音节组=单字；dp[b] 里经更短切法拼出的 提+安 不算），
        // true 只收纯词边路径（单字拼凑的前缀与整串候选同属垃圾，不重复）。
        let take = |states: &[PathState],
                    raw: usize,
                    cap: usize,
                    word_group: bool,
                    out: &mut Vec<PrefixCandidate>| {
            let n0 = out.len();
            for st in states {
                let ok = if word_group {
                    st.n_single == 0 && st.n_words > 0
                } else {
                    st.n_single == 1 && st.n_words == 0
                };
                if !ok || st.text.is_empty() || out.iter().any(|c| c.text == st.text) {
                    continue;
                }
                out.push(PrefixCandidate { text: st.text.clone(), raw_len: raw });
                if out.len() - n0 >= cap {
                    break;
                }
            }
        };
        // 1) 首音节各切法：flat[..b] 自成音节的对齐边界，**长的在前**（引擎
        //    切分一贯最长匹配优先：tianya 的首音节是 tian 不是 ti；xian 不是
        //    xi——要 Xi+an 打撇号，墙内边界自动出局）。短切法作备选组跟在
        //    主组之后——fangan 的"方"（fang）与"反"（fan）都要够得着。
        let mut first: Vec<(usize, usize)> = p
            .bounds
            .iter()
            .copied()
            .filter(|&(b, _)| {
                b < len
                    && !crate::dict::wall_in(&p.walls, 0, b)
                    && fuzzy.is_syllable_compat(&p.flat[..b])
            })
            .collect();
        first.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        for (gi, &(b, raw)) in first.iter().enumerate() {
            let cap = match gi {
                0 => FIRST_CAP,
                g if g <= ALT_GROUPS => ALT_CAP,
                _ => break,
            };
            take(&dp[b], raw, cap, false, &mut block);
        }
        // 1b) 单字溢出（候选不修剪）：主切法 + 备选切法各自其余有字频的单字，
        //     取自词库单字索引、按有效分降序；与块（含其后加入的纯词前缀——
        //     多字词，不会与单字同文本）及彼此去重。
        let mut listed: HashSet<String> = block.iter().map(|c| c.text.clone()).collect();
        for &(b, raw) in first.iter().take(ALT_GROUPS + 1) {
            for ch in self.single_chars(&p.flat[..b]) {
                if ch.has_weight && listed.insert(ch.word.to_string()) {
                    overflow.push(PrefixCandidate { text: ch.word.into_owned(), raw_len: raw });
                }
            }
        }
        // 2) 纯词前缀组（北京 / 中国）。候选 = 主首音节之后、带纯词路径的对齐
        //    边界。按组内最优分数取前 WORD_GROUPS 组、分数高的在前——切分歧义
        //    下"由近到远"会让同音前缀抢名额/占前排（beijingzhake：更近的
        //    北吉/被禁 组挤掉 北京 组），最可能成词的前缀理应最先被看到。
        if let Some(&(b0, _)) = first.first() {
            let mut ranked: Vec<(f64, usize, usize)> = p
                .bounds
                .iter()
                .copied()
                .filter(|&(b, _)| b > b0 && b < len)
                .filter_map(|(b, raw)| {
                    let best = dp[b]
                        .iter()
                        .filter(|st| st.n_single == 0 && st.n_words > 0 && !st.text.is_empty())
                        .map(|st| st.score)
                        .fold(f64::NEG_INFINITY, f64::max);
                    (best > f64::NEG_INFINITY).then_some((best, b, raw))
                })
                .collect();
            ranked.sort_by(|x, y| {
                y.0.partial_cmp(&x.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(x.1.cmp(&y.1))
            });
            ranked.truncate(WORD_GROUPS);
            for (_, b, raw) in ranked {
                take(&dp[b], raw, WORD_CAP, true, &mut block);
            }
        }
        (block, overflow)
    }

    /// 该音节的全部单字（「候选不修剪」）：词库单字索引 + 学习层单字合并，
    /// 按有效分降序、同文本去重（学习条目分更高，自然在前、词库重复项被
    /// 去掉）。模糊音开时合并等价音节。
    fn single_chars(&self, syl: &str) -> Vec<SingleChar> {
        let mut out: Vec<SingleChar> = Vec::new();
        let learned = self.learned.read().unwrap();
        let take_syl = |v: &str, out: &mut Vec<SingleChar>| {
            if let Some(list) = self.singles.get(v) {
                out.extend(list.iter().cloned());
            }
            if let Some(entries) = learned.by_first.get(v) {
                for e in entries {
                    if e.n_syl == 1 && e.word.chars().count() == 1 {
                        out.push(SingleChar {
                            word: Cow::Owned(e.word.clone()),
                            score: e.score,
                            has_weight: true,
                        });
                    }
                }
            }
        };
        let fuzzy = self.input().fuzzy;
        if fuzzy.on() {
            fuzzy.for_variants(syl, &mut |v| take_syl(v, &mut out));
        } else {
            take_syl(syl, &mut out);
        }
        out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        out.dedup_by(|a, b| a.word == b.word);
        out
    }

    /// S1 片段级重排（AI_PLAN P1 第二步）: 反查一条候选文本的词级切分。
    /// 仅在 LLM 整句就绪的重排时机调用（每次 ≤9 条候选），不进按键热路径。
    /// 受约束 DFS：只走 match_span 中"词文本与候选文本对应位置全等"的边，
    /// 长词优先（确定性）。词库无全覆盖切分（学习条目/缩写补位候选/异体
    /// 文本）→ None——重排侧得 0 分、静默不提升。音节序号沿 DFS 路径累计
    /// （segs 的可覆盖前缀含死端位置，不能当地标用）。
    pub fn explain(&self, input: &str, text: &str) -> Option<Vec<ExplainSpan>> {
        let norm = normalize(input);
        if norm.is_empty() || text.is_empty() {
            return None;
        }
        // R9: 走当前模糊配置（重排与查询同口径）；墙不适用——explain 的
        // 入参是 normalize 后的串（撇号已剥，切分为超集，仅影响打分精度）。
        let fuzzy = self.input().fuzzy;
        let (segs, syl_at) = self.seg_index(&norm, &[], fuzzy);
        let ctx = crate::dict::MatchCtx { segs: &segs, syl_at: &syl_at, walls: &[], fuzzy };
        let mut out = Vec::new();
        let mut failed: std::collections::HashSet<(usize, usize)> = Default::default();
        self.explain_dfs(&norm, &ctx, text, 0, 0, 0, &mut out, &mut failed)?;
        Some(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn explain_dfs(
        &self,
        norm: &str,
        ctx: &crate::dict::MatchCtx,
        text: &str,
        norm_pos: usize,
        text_pos: usize,
        syl_idx: usize,
        out: &mut Vec<ExplainSpan>,
        failed: &mut std::collections::HashSet<(usize, usize)>,
    ) -> Option<()> {
        if norm_pos == norm.len() {
            return (text_pos == text.len()).then_some(());
        }
        if failed.contains(&(norm_pos, text_pos)) {
            return None;
        }
        let mut edges = self.dict.match_span_ctx(norm, norm_pos, ctx);
        edges.sort_by(|a, b| {
            b.2.cmp(&a.2).then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        });
        for (word, _score, consumed, n_syl, _partial) in edges {
            let t_end = text_pos + word.len();
            // is_char_boundary: 扩展 B 区 4 字节汉字使"词尾字节偏移"可能落在
            // 文本多字节字符中间——按不匹配处理（词首对不上自然切不出该词）
            if t_end > text.len()
                || !text.is_char_boundary(t_end)
                || &text[text_pos..t_end] != word
            {
                continue;
            }
            let n_end = norm_pos + consumed;
            out.push(ExplainSpan {
                byte_start: text_pos,
                byte_end: t_end,
                syl_start: syl_idx,
                syl_end: syl_idx + n_syl,
            });
            if self
                .explain_dfs(norm, ctx, text, n_end, t_end, syl_idx + n_syl, out, failed)
                .is_some()
            {
                return Some(());
            }
            out.pop();
        }
        failed.insert((norm_pos, text_pos));
        None
    }

    /// S2 语音拼音引导（AI_RESEARCH S U4/R6）: 文本逐字读音标注（词库字表反查）。
    /// 每次语音整理调用一次（O(词库) ~20ms，语音路径不敏感），不做常驻缓存。
    pub fn annotate_pinyin(&self, text: &str) -> Option<String> {
        crate::pinyin::PinyinTable::from_dict(&self.dict).annotate(text)
    }

    /// P3-B1: 缩写补位。词条音节首字母序列与 norm 全等（音节数 == 字母数）
    /// 才命中；权重降序、去重（不重复全拼已有候选）、只补到 limit。
    fn fill_abbrev(&self, norm: &str, limit: usize, out: &mut Vec<Candidate>, learned: &LearnedDict) {
        let nb = norm.as_bytes();
        let first = nb[0];
        if !(b'a'..=b'z').contains(&first) {
            return;
        }
        let mut scored: Vec<(f64, &str)> = Vec::new();
        // 复用 by_first 首音节索引: 只扫首字母相符的桶（"sj" ≈ 20 桶 ~2.5 万条，
        // 每条先比音节数再比首字母序列，实测亚毫秒；无需额外常驻索引）。
        for (key, entries) in &self.dict.by_first {
            if key.as_bytes().first() != Some(&first) {
                continue;
            }
            for e in entries {
                if e.n_syl == nb.len() && initials_match(&e.py, e.n_syl, nb) {
                    scored.push((e.score, e.word));
                }
            }
        }
        // 学习条目同口径（有效权重 = 词库原权重 + count×unit，score 预算好）
        for entries in learned.by_first.values() {
            for e in entries {
                if e.n_syl == nb.len() && initials_match(&e.py, e.n_syl, nb) {
                    scored.push((e.score, &e.word));
                }
            }
        }
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        for (_s, w) in scored {
            if out.len() >= limit {
                break;
            }
            if out.iter().any(|c| c.text == w) {
                continue;
            }
            out.push(Candidate { text: w.to_string(), comment: None });
        }
    }

    /// beam 主体：返回全部切点的状态表 `dp`（每个位置已按分数降序并截到
    /// BEAM 条；串尾位只排序不截）与切分点表 `segs`。整串候选走 `assemble`；
    /// 前缀候选（`prefix_from`）复用中间切点的 `dp`，不另跑一遍搜索。
    /// R9: beam 全量上下文。fuzzy 关闭时 syl_at 仍预建（match_span_ctx
    /// 精确路径用它替代逐 l 的 is_syllable 扫描，热路径同款收益）。
    fn beam(&self, norm: &str, walls: &[usize], detail: bool) -> (Vec<Vec<PathState>>, Vec<bool>) {
        let len = norm.len();
        let cfg = self.input();
        let (segs, syl_at) = self.seg_index(norm, walls, cfg.fuzzy);
        let ctx = crate::dict::MatchCtx { segs: &segs, syl_at: &syl_at, walls, fuzzy: cfg.fuzzy };
        // 学习覆盖层快照（Arc 克隆，µs 级）；空层时零额外开销
        let learned = Arc::clone(&self.learned.read().unwrap());
        const BEAM: usize = 32;
        let mut dp: Vec<Vec<PathState>> = vec![Vec::new(); len + 1];
        dp[0].push(PathState {
            text: String::new(),
            score: 0.0,
            n_single: 0,
            n_words: 0,
            partial: false,
            n_assoc: 0,
            edges: Vec::new(),
        });

        for pos in 0..len {
            // 先剪枝再扩展（dp[pos] 由之前的位置填充）
            dp[pos].sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
            dp[pos].truncate(BEAM);
            if dp[pos].is_empty() {
                continue;
            }
            let cur = dp[pos].clone();
            let mut edges = self.dict.match_span_ctx(norm, pos, &ctx);
            // A17: 前缀联想边——仅整串起点注入。常量级数量（ASSOC_TOPK），
            // 不参与 top-64 剪枝；consumed=整串长，直达 dp[len]。
            // partial=true → assemble_tiers 分进组合层：词库层精确命中
            // （坐看天外）恒排联想句之前，A15「精确命中排前」结构性保持。
            if pos == 0 && len > 0 {
                for (word, wscore, consumed, ns, _) in self.assoc_edges(norm, &ctx) {
                    for st in &cur {
                        let mut next = st.clone();
                        next.text.push_str(word);
                        next.score += wscore - self.ln_corpus;
                        next.partial = true;
                        next.n_words += 1;
                        next.n_assoc += 1;
                        if detail {
                            next.edges.push(PathEdge {
                                word: word.to_string(),
                                weight: wscore.exp() - 1.0,
                                n_syl: ns,
                                partial: true,
                                learned: false,
                                assoc: true,
                            });
                        }
                        dp[pos + consumed].push(next);
                    }
                }
                if !learned.is_empty() {
                    for (word, wscore, consumed, ns, _) in
                        self.learned_assoc_edges(&learned, norm, &ctx)
                    {
                        for st in &cur {
                            let mut next = st.clone();
                            next.text.push_str(&word);
                            next.score += wscore - self.ln_corpus;
                            next.partial = true;
                            next.n_words += 1;
                            next.n_assoc += 1;
                            if detail {
                                next.edges.push(PathEdge {
                                    word: word.clone(),
                                    weight: wscore.exp() - 1.0,
                                    n_syl: ns,
                                    partial: true,
                                    learned: true,
                                    assoc: true,
                                });
                            }
                            dp[pos + consumed].push(next);
                        }
                    }
                }
            }
            // 边剪枝：状态×边 的笛卡尔积每边要克隆字符串，高频音节的边可达数百条；
            // 只保留得分最高的 top-64（与 beam 同量级，近似不影响 k-best 质量）。
            // §3.3: "恰好完整覆盖输入的全匹配边"绝不剪——实测它们常是分数
            // 最低的一批（十佳 252 vs 时间 169881），top-64 会把真词砍在池外
            // （#8 "高频单字组合压过真词"的另一半真相：真词根本没进池）。
            // 此类边数量极小（整串拼音精确相等的词条），不构成性能威胁。
            // #30④：pos==0 的 partial 全覆盖边同样豁免——它们是组合层
            // ext1（真词/单字延伸）与 phantom（拼字）两档的原料，池级剪掉
            // 则 A15 三档无从谈起；此类边只在输入断在音节中途时产生、量级
            // 极小，豁免不损剪枝目的。pos>0 的 partial 尾边照剪（多单元路径
            // 的中尾段，非 ext1 类）。
            if edges.len() > 64 {
                let (mut exact, rest): (Vec<_>, Vec<_>) = edges
                    .into_iter()
                    .partition(|(_, _, consumed, _, partial)| {
                        pos + consumed == len && (!*partial || pos == 0)
                    });
                let mut rest = rest;
                if rest.len() > 64 {
                    rest.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
                    rest.truncate(64);
                }
                exact.extend(rest);
                edges = exact;
            }
            for st in &cur {
                for (word, wscore, consumed, ns, partial) in &edges {
                    let single = *ns == 1;
                    let mut next = st.clone();
                    next.text.push_str(word);
                    next.score += wscore - self.ln_corpus;
                    next.partial |= *partial;
                    if single {
                        next.n_single += 1;
                    } else {
                        next.n_words += 1;
                    }
                    if detail {
                        next.edges.push(PathEdge {
                            word: word.to_string(),
                            weight: wscore.exp() - 1.0,
                            n_syl: *ns,
                            partial: *partial,
                            learned: false,
                            assoc: false,
                        });
                    }
                    // Bug 1 修复后 consumed 为相对 pos 的字节数，pos+consumed <= len 恒成立
                    dp[pos + consumed].push(next);
                }
                // M4: 学习词条作为普通边并入（通常空层，零成本）。学习词条
                // 不参与 top-64 剪枝（条数极少且是明确的学习信号，不该被挤掉）。
                if !learned.is_empty() {
                    for (word, wscore, consumed, ns, partial) in
                        self.learned_edges(&learned, norm, pos, &ctx)
                    {
                        let single = ns == 1;
                        let mut next = st.clone();
                        next.text.push_str(&word);
                        next.score += wscore - self.ln_corpus;
                        next.partial |= partial;
                        if single {
                            next.n_single += 1;
                        } else {
                            next.n_words += 1;
                        }
                        if detail {
                            next.edges.push(PathEdge {
                                word,
                                weight: wscore.exp() - 1.0,
                                n_syl: ns,
                                partial,
                                learned: true,
                                assoc: false,
                            });
                        }
                        dp[pos + consumed].push(next);
                    }
                }
            }
        }

        dp[len].sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
        (dp, segs)
    }

    /// 诊断路径（§3.3 diagnose）：beam → 分层装配，词库层在前、组合层在后，
    /// 取前 k 条 PathScore。
    fn beam_paths(&self, norm: &str, walls: &[usize], k: usize, detail: bool) -> Vec<PathScore> {
        let (mut dp, segs) = self.beam(norm, walls, detail);
        let (dict_tier, combos) = self.assemble_tiers(&mut dp, &segs, norm, usize::MAX);
        let to_score = |st: PathState, dict_tier: bool| PathScore {
            text: st.text,
            score: st.score,
            n_single: st.n_single as usize,
            n_words: st.n_words as usize,
            dict_tier,
            edges: st.edges,
        };
        dict_tier
            .into_iter()
            .map(|st| to_score(st, true))
            .chain(combos.into_iter().map(|st| to_score(st, false)))
            .take(k)
            .collect()
    }

    /// dp[pos] 的状态: PathState（文本, 原始分, 单字/词边数, 边明细）。
    /// §3.3 质量过滤（惩罚/阈值）在最终装配期统一做——池级豁免
    /// （"存在词边路径才启用"）无法在单条边扩展时判定。
    /// `dp` 可变：串尾整池 `mem::take` 走（不 clone——见 assemble_candidates 注）。
    ///
    /// 「候选不修剪」（FEATURES §2.1/A15，2026-12-03）——整串路径池分两层返回
    /// `(词库层, 组合层)`，各自按分降序：
    /// - **词库层**：`dp[len]` 里恰好一条精确边的路径，即整串命中的词库词/
    ///   学习词（单音节输入 = 该音节全部单字）。永不剪：不受相对阈值与 `k`
    ///   截断，装配时也不受 `limit` 约束，整体排在组合层之前（先查词库）。
    /// - **组合层**：其余路径——多边路径、边打边出的补全（partial）、cut 回退。
    ///   这三类保持原有分数序（补全不被同池单字压下去）；惩罚与阈值只作用
    ///   于本层，阈值基线仍是全局首位；按 `k` 截断。
    /// 质量关（`LINGXI_CAND_QUALITY=0`）= 回滚纯概率序：不分层，全部进组合层。
    fn assemble_tiers(
        &self,
        dp: &mut [Vec<PathState>],
        segs: &[bool],
        norm: &str,
        k: usize,
    ) -> (Vec<PathState>, Vec<PathState>) {
        let len = norm.len();

        // 边打边出：若输入末尾是无法独立成音节的不完整前缀（如 zhongg 的 g），
        // 同时给出只覆盖到最近完整切点的候选（如 中），与 g* 补全候选（如 中国）。
        let cut = (0..len).rev().find(|&p| {
            segs[p]
                && !dp[p].is_empty()
                && !crate::syllables::is_syllable(&norm[p..])
                && !crate::syllables::syllables_with_prefix(&norm[p..]).is_empty()
        });
        let full: Vec<PathState> = std::mem::take(&mut dp[len]);
        let (mut dict_tier, rest): (Vec<PathState>, Vec<PathState>) = if self.quality.on {
            full
                .into_iter()
                .partition(|st| !st.partial && st.n_single + st.n_words == 1)
        } else {
            (Vec::new(), full)
        };
        // 组合层三档硬分（2026-12-07 主人实机「nuanshuip→暖水平」）：末边
        // partial（尾音节只打了声母）的**多单元**整串路径是拼字猜测，高频
        // 单元的 ln 和（学习加成再放大，实机 diagnose 实测差 ~18 nat）能把
        // 真词延伸（暖水瓶=单单元 partial）压出首屏——分数惩罚在这个量级
        // 前不可靠，硬分三档：certain（完整边：cut 回退 + 精确全覆盖组合）
        // → ext1（partial 单单元：真词/单字延伸）→ phantom（partial 多单
        // 元拼字组合垫底）；档内保持分数序。zhongg→中 首位由 certain 档
        // 结构性保住；逐字确认走前缀候选块，不依赖 phantom 档。
        let mut certain: Vec<PathState> = Vec::new();
        let mut ext1: Vec<PathState> = Vec::new();
        let mut phantom: Vec<PathState> = Vec::new();
        for st in rest {
            if st.partial {
                if st.n_single + st.n_words == 1 {
                    ext1.push(st);
                } else {
                    phantom.push(st);
                }
            } else {
                certain.push(st);
            }
        }
        if let Some(cut) = cut {
            // dp[cut] 在 beam 循环里已排序并截到 BEAM（cut < len）
            certain.extend(dp[cut].iter().cloned());
        }
        let sort_desc = |v: &mut Vec<PathState>| {
            v.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal))
        };
        sort_desc(&mut dict_tier);
        sort_desc(&mut certain);
        sort_desc(&mut ext1);
        sort_desc(&mut phantom);
        self.apply_quality(&dict_tier, &mut certain, &mut ext1, &mut phantom);
        let mut combos = certain;
        combos.append(&mut ext1);
        combos.append(&mut phantom);
        // A15 补强（2026-12-07 主人拍板「暖水平不该出现」）：输入完整且词库
        // 整串真词命中在场时，组合层只留 **A17 联想边路径**（学习层整句/
        // 长词联想不可弃），拼字组合整体不装配——真词+逐字块已覆盖全部选词
        // 通路（暖水平=暖+水平 类无展示价值）。注意输入串恰等于某词连写拼音
        // 时（xian=西安）词库层非空，联想豁免正是为此；partial 尾输入词库层
        // 必空，不受影响（nuanshuip 类 cut 回退/真词延伸照旧）。质量关（回滚
        // 钉）时保留旧形态。
        if self.quality.on && !dict_tier.is_empty() {
            combos.retain(|p| p.n_assoc > 0);
        }
        combos.truncate(k);
        (dict_tier, combos)
    }

    /// §3.3 候选质量（ROADMAP #8）：对**组合层**做两步过滤；词库层只读
    /// （提供阈值基线与池级豁免判定），一条不丢（候选不修剪）。
    /// **池级豁免**：所有档里都不存在任何词边路径（生僻名等纯单字输入）时整池
    /// 跳过——惩罚与阈值都只在"有单词候选"时启用，绝不截空、绝不打乱
    /// 纯单字输入的既有排序（zhongg→中 的首位不变量由此结构性保住）。
    /// 1) 方案 B：n_single≥2 的路径罚 single_penalty×n_single——"是+家"
    ///    这类高频双单字组合压过真词的解；单边路径（中/cut 回退/单字输入）
    ///    豁免，"中 vs 中国"实测只差 1.27 nat，逐边惩罚会掀翻 E2E 首位。
    /// 2) 方案 A：相对 top1 超 rel_threshold 的路径丢弃——清第 2 页起的
    ///    低概率长尾（令系/另系类）。top1 = 全局首位（词库层首位不罚）。
    /// 2026-12-07 档位化（主人实机「nuanshuip→暖水平」）：只处理
    /// certain/phantom 两档；**ext1（partial 单单元=真词/单字延伸）豁免
    /// 修剪**——它是"词库整串命中"的 partial 形态（暖水瓶），同吃候选
    /// 不修剪，否则真词延伸会被 T=10 修剪掉、首屏只剩拼字组合。
    fn apply_quality(
        &self,
        dict_tier: &[PathState],
        certain: &mut Vec<PathState>,
        ext1: &mut Vec<PathState>,
        phantom: &mut Vec<PathState>,
    ) {
        if !self.quality.on
            || !certain
                .iter()
                .chain(phantom.iter())
                .chain(ext1.iter())
                .chain(dict_tier.iter())
                .any(|p| p.n_words > 0)
        {
            return;
        }
        let a = self.quality.single_penalty;
        if a > 0.0 {
            for p in certain.iter_mut().chain(phantom.iter_mut()) {
                if p.n_single >= 2 {
                    p.score -= a * p.n_single as f64;
                }
            }
            let sort_desc = |v: &mut Vec<PathState>| {
                v.sort_by(|x, y| {
                    y.score.partial_cmp(&x.score).unwrap_or(std::cmp::Ordering::Equal)
                })
            };
            sort_desc(certain);
            sort_desc(phantom);
        }
        let top = certain
            .first()
            .map(|p| p.score)
            .into_iter()
            .chain(phantom.first().map(|p| p.score))
            .chain(ext1.first().map(|p| p.score))
            .chain(dict_tier.first().map(|p| p.score))
            .fold(f64::NEG_INFINITY, f64::max);
        let t = top - self.quality.rel_threshold;
        certain.retain(|p| p.score >= t);
        phantom.retain(|p| p.score >= t);
        // ext1 档分层修剪：真词延伸（n_words=1，如 beij→北京）= 词库整串
        // 命中的 partial 形态，同吃「候选不修剪」豁免；单字延伸（zh→啁咫…）
        // 是猜测补全，照常修长尾（退化短输入不至于刷满整页 rare 字）。
        ext1.retain(|p| p.n_words > 0 || p.score >= t);
    }

    /// §3.3 诊断模式：返回（与生产同口径过滤后的）beam 路径档案——
    /// 分数、单字/词边构成、逐边权重，供 `lingxi-server diagnose` 统计
    /// 垃圾候选来源。n 即展示深度（不乘 3，末尾即真实被截断处）。
    /// R9: 与 query 同走 prepare（双拼解码 + 撇号墙）。
    pub fn diagnose_paths(&self, input: &str, n: usize) -> Vec<PathScore> {
        let p = self.prepare(input);
        if p.flat.is_empty() {
            return vec![];
        }
        self.beam_paths(&p.flat, &p.walls, n, true)
    }

    /// starts[i]=true 表示 norm[..i] 可被完整音节覆盖；syl_at[i] = 自 i
    /// 起头的合法音节长度（供 match_span_ctx 免 is_syllable 线性扫描）。
    /// R9: 墙——任何覆盖转移不得把墙含在内部（墙必须落在音节边界）；
    /// 模糊——`fuzzy.is_syllable_compat`（存在等价合法音节即可覆盖）。
    fn seg_index(&self, norm: &str, walls: &[usize], fuzzy: crate::fuzzy::Fuzzy) -> (Vec<bool>, Vec<Vec<u8>>) {
        let len = norm.len();
        let mut dp = vec![false; len + 1];
        let mut syl_at: Vec<Vec<u8>> = vec![Vec::new(); len];
        dp[0] = true;
        for i in 0..len {
            let rest = &norm[i..];
            for l in 1..=6.min(rest.len()) {
                if !rest.is_char_boundary(l) {
                    continue;
                }
                if walls.iter().any(|&w| w > i && w < i + l) {
                    continue;
                }
                if fuzzy.is_syllable_compat(&rest[..l]) {
                    syl_at[i].push(l as u8);
                    if dp[i] {
                        dp[i + l] = true;
                    }
                }
            }
        }
        (dp, syl_at)
    }

    /// 学习词条在 norm[pos..] 的匹配边，规则与 Dictionary::match_span 一致
    /// （含 R9 墙/模糊，走查共用 dict::match_entry）：
    /// 返回 (词, ln(权重+1), 消耗字节数, 音节数, 部分匹配)。
    /// 学习条目数量极小（人为上限），逐条线性即可，无需词库的剪枝结构。
    fn learned_edges(
        &self,
        learned: &LearnedDict,
        norm: &str,
        pos: usize,
        ctx: &crate::dict::MatchCtx,
    ) -> Vec<(String, f64, usize, usize, bool)> {
        let mut out = Vec::new();
        let rest = &norm[pos..];
        let try_bucket = |v: &str,
                              out: &mut Vec<(String, f64, usize, usize, bool)>| {
            let Some(entries) = learned.by_first.get(v) else { return };
            for e in entries {
                if let Some((consumed, partial)) = crate::dict::match_entry(
                    &e.py,
                    &e.py_joined,
                    e.n_syl,
                    e.last_syl_len,
                    norm,
                    pos,
                    ctx,
                ) {
                    out.push((e.word.clone(), e.score, consumed, e.n_syl, partial));
                }
            }
        };
        if ctx.syl_at.is_empty() {
            for l in 1..=6.min(rest.len()) {
                if !rest.is_char_boundary(l) {
                    continue;
                }
                let syl = &rest[..l];
                if crate::dict::wall_in(ctx.walls, pos, pos + l) {
                    continue;
                }
                if ctx.fuzzy.on() {
                    ctx.fuzzy.for_variants(syl, &mut |v| try_bucket(v, &mut out));
                } else if crate::syllables::is_syllable(syl) {
                    try_bucket(syl, &mut out);
                }
            }
        } else {
            for &l in ctx.syl_at.get(pos).into_iter().flatten() {
                let syl = &rest[..l as usize];
                if crate::dict::wall_in(ctx.walls, pos, pos + l as usize) {
                    continue;
                }
                if ctx.fuzzy.on() {
                    ctx.fuzzy.for_variants(syl, &mut |v| try_bucket(v, &mut out));
                } else {
                    try_bucket(syl, &mut out);
                }
            }
        }
        out
    }

    /// A17 长词前缀联想（2026-12-06）：输入恰为词条前 N 个**完整音节**的
    /// 连写（词条多出至少一个完整音节）时，词条作为整串候选边返回——
    /// 搜狗式中途联想（打 zuokantianwai 出「坐看天外云卷云舒」）。
    /// 仅整串起点调用（beam pos==0）。与既有机制的分工：末音节打到一半
    /// （shiji→实际）走 match_entry 的 partial；残缺尾巴（zhongg 的 g）
    /// 走 g* 补全/cut 回退；本函数只补「多出完整音节」的空档——此前的
    /// 通路为零，真前缀长词完全不可达。
    /// 前置条件缺一不可（安全性）：
    /// - `segs[len]`：整串可被完整音节覆盖——打到一半的字母尾巴不联想；
    /// - `walls` 空：撇号是用户显式切分（xi'an 是 xi|an），整串联想边会
    ///   把墙含在内部（违反墙语义），有墙直接不触发；
    /// - **音节对齐**（双保险）：连写前缀 `py_joined.starts_with(norm)` 之外，
    ///   还须逐音节累计长度恰好 ==n——连写比较不保音节对齐，输入末音节
    ///   横跨词条音节时会假阳性（「shijian」=shi|jian 撞上词条
    ///   shi|jia|neng 的连写前缀 shijian；shijiane 撞 shijianeng 同理），
    ///   既有 match_entry 靠中间音节切分点判定挡住这类命中，联想边以
    ///   累计对齐同效；对齐后缺失音节数 = n_syl − typed；
    /// - 模糊音开启时不触发（连写比较无模糊折叠；模糊音默认关，主人拍板）。
    /// 分数 = score − ASSOC_PENALTY×缺失音节数；topK 截断后按分降序返回。
    fn assoc_edges(
        &self,
        norm: &str,
        ctx: &crate::dict::MatchCtx,
    ) -> Vec<(&'static str, f64, usize, usize, bool)> {
        let n = norm.len();
        let mut scored: Vec<(f64, &'static str, usize)> = Vec::new();
        if n > 0
            && ctx.walls.is_empty()
            && ctx.segs.get(n).copied().unwrap_or(false)
            && !ctx.fuzzy.on()
        {
            let try_bucket = |syl: &str, scored: &mut Vec<(f64, &'static str, usize)>| {
                let Some(entries) = self.dict.by_first.get(syl) else { return };
                for e in entries {
                    if e.weight < ASSOC_MIN_WEIGHT
                        || e.py_joined.len() <= n
                        || !e.py_joined.starts_with(norm)
                    {
                        continue;
                    }
                    let Some(typed) = syl_aligned_typed(&e.py, n) else { continue };
                    let missing = e.n_syl - typed;
                    scored.push((e.score - ASSOC_PENALTY * missing as f64, e.word, e.n_syl));
                }
            };
            if ctx.syl_at.is_empty() {
                // match_span 线性入口（测试便捷路径）：1..=6 扫合法首音节
                for l in 1..=6.min(n) {
                    if norm.is_char_boundary(l) && crate::syllables::is_syllable(&norm[..l]) {
                        try_bucket(&norm[..l], &mut scored);
                    }
                }
            } else {
                for &l in ctx.syl_at.first().into_iter().flatten() {
                    try_bucket(&norm[..l as usize], &mut scored);
                }
            }
            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            scored.truncate(ASSOC_TOPK);
        }
        scored
            .into_iter()
            .map(|(s, w, ns)| (w, s, n, ns, true))
            .collect()
    }

    /// A17 学习层联想（assoc_edges 的学习条目版）：个人打过的整句是联想的
    /// 第一来源（主人例：打过两次的「坐看天外云卷云舒」），全量参与不吃
    /// 权重门槛——学习条目人为上限（learned.dict.yaml 条数极少），扫桶
    /// 线性即可。
    fn learned_assoc_edges(
        &self,
        learned: &LearnedDict,
        norm: &str,
        ctx: &crate::dict::MatchCtx,
    ) -> Vec<(String, f64, usize, usize, bool)> {
        let n = norm.len();
        let mut scored: Vec<(f64, String, usize)> = Vec::new();
        if n > 0
            && ctx.walls.is_empty()
            && ctx.segs.get(n).copied().unwrap_or(false)
            && !ctx.fuzzy.on()
        {
            let try_bucket = |syl: &str, scored: &mut Vec<(f64, String, usize)>| {
                let Some(entries) = learned.by_first.get(syl) else { return };
                for e in entries {
                    if e.py_joined.len() <= n || !e.py_joined.starts_with(norm) {
                        continue;
                    }
                    let Some(typed) = syl_aligned_typed(&e.py, n) else { continue };
                    let missing = e.n_syl - typed;
                    scored.push((e.score - ASSOC_PENALTY * missing as f64, e.word.clone(), e.n_syl));
                }
            };
            if ctx.syl_at.is_empty() {
                for l in 1..=6.min(n) {
                    if norm.is_char_boundary(l) && crate::syllables::is_syllable(&norm[..l]) {
                        try_bucket(&norm[..l], &mut scored);
                    }
                }
            } else {
                for &l in ctx.syl_at.first().into_iter().flatten() {
                    try_bucket(&norm[..l as usize], &mut scored);
                }
            }
            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            scored.truncate(ASSOC_TOPK);
        }
        scored
            .into_iter()
            .map(|(s, w, ns)| (w, s, n, ns, true))
            .collect()
    }

    /// A19 句尾联想（2026-12-06）：给定已上屏词的拼音（空格分音节，如
    /// "sheng ri"），返回词库中以它为前缀的更长词条（成组词）——
    /// (源词, 剩余文本, 剩余拼音, 排序分) 降序 top-k。如 "sheng ri" →
    /// 词条「生日快乐」→ ("生日快乐", "快乐", "kuai le", …)。
    /// 源词列供 protocol assoc_next 做「A17 前缀选中 × A19 句尾联想」互斥
    /// （2026-12-07 主人实机：前缀选中上屏后，已打拼音是整词前缀，本函数
    /// 会把**刚上屏词自己**拆出剩余部分发回——闲看庭前花开花落→庭前花开花落；
    /// 调用方跳过源头=刚上屏词的条目）。
    /// 复用 A17 联想的音节对齐判定（杜绝跨边界假前缀）与首音节桶扫描；
    /// 与 A17 的分工：A17 是「输入打到一半」的组合态候选，本函数是
    /// 「已上屏词」的下一个词查询（server assoc_next op 调用，不在逐键
    /// 热路径上）。中文词一字一音节恒成立，剩余文本=word.chars().skip(typed)。
    /// 学习层同口径参与（个人长词成组）；模糊音不折叠（同 A17 口径）。
    /// `min_weight`：词库词条参与门槛（A19 降噪 2026-12-07 conf 可调，
    /// 缺省 5 万；调用方传 InputCfg::assoc_dict_min_weight）。
    pub fn assoc_after(
        &self,
        py: &str,
        k: usize,
        min_weight: f64,
    ) -> Vec<(String, String, String, f64)> {
        let norm = py.trim().to_lowercase().replace('ü', "v");
        let joined = norm.replace(' ', "");
        let n = joined.len();
        if n == 0 {
            return vec![];
        }
        // 查询音节序列（上屏词注音的分段是权威的）：连写前缀相等 ⇏ 分段
        // 一致（daxian=da|xian 也=da|xi|an），逐段比对见 scan_one（#30①）。
        let q_syls: Vec<&str> = norm.split(' ').filter(|s| !s.is_empty()).collect();
        // 首音节桶键：上屏词的注音本就是合法音节序列，取第一段直查。
        let first = norm.split(' ').next().unwrap_or(&norm).to_string();
        // 词条命中判定与 A17 assoc_edges 同构（连写前缀 + 音节对齐 + 分段
        // 一致三保险）；输出 (源词, 剩余文本, 剩余拼音, 排序分)。
        // 中文词一字一音节恒成立。
        let mut out: Vec<(f64, String, String, String)> = Vec::new();
        let scan_one = |word: &str, epy: &str, py_joined: &str, weight: f64,
                            score: f64, n_syl: usize,
                            out: &mut Vec<(f64, String, String, String)>| {
            if weight < min_weight
                || py_joined.len() <= n
                || !py_joined.starts_with(&joined)
            {
                return;
            }
            let Some(typed) = syl_aligned_typed(epy, n) else {
                return;
            };
            // 分段一致守卫（#30①）：词条前 typed 个音节必须与查询音节序列
            // 逐段相等——拦 [da][xi][an][…] 分段词条冒充 [da][xian] 的连写
            // 前缀命中（大西安的→「的」误入「大仙」的联想）。
            if epy.split(' ').take(typed).ne(q_syls.iter().copied()) {
                return;
            }
            let rest_py = epy.split(' ').skip(typed).collect::<Vec<_>>().join(" ");
            let rest_text: String = word.chars().skip(typed).collect();
            if !rest_text.is_empty() {
                out.push((
                    score - ASSOC_PENALTY * (n_syl - typed) as f64,
                    word.to_string(),
                    rest_text,
                    rest_py,
                ));
            }
        };
        if let Some(entries) = self.dict.by_first.get(first.as_str()) {
            for e in entries {
                scan_one(e.word, e.py, &e.py_joined, e.weight, e.score, e.n_syl, &mut out);
            }
        }
        let learned = Arc::clone(&self.learned.read().unwrap());
        for (key, entries) in learned.by_first.iter() {
            if *key != first {
                continue;
            }
            for e in entries {
                scan_one(&e.word, &e.py, &e.py_joined, f64::MAX, e.score, e.n_syl, &mut out);
            }
        }
        out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        out.truncate(k);
        out.into_iter()
            .map(|(score, src, rest_text, rest_py)| (src, rest_text, rest_py, score))
            .collect()
    }
}

/// 音节对齐判定（A17 联想共用）：输入连写长度 n 是否恰等于词条 py 前
/// typed 个音节的连写长度。逐音节累计长度：恰等 → Some(typed)；中途越过
/// n（输入末音节横跨词条音节边界，如 shijian 末音节 jian 撞词条
/// shi|jia|neng）→ None。连写前缀比较只保证对应段逐字节相等、不保证
/// 分段一致（daxian=da|xian 也=da|xi|an）——A17 侧输入分段即用户按键
/// 切分，同串异段出词可辩护；assoc_after 手持上屏词权威分段，另做
/// 逐段相等守卫（#30①）。
fn syl_aligned_typed(py: &str, n: usize) -> Option<usize> {
    let mut acc = 0usize;
    let mut typed = 0usize;
    for s in py.split(' ') {
        acc += s.len();
        typed += 1;
        if acc == n {
            return Some(typed);
        }
        if acc > n {
            return None;
        }
    }
    None
}

/// 建单字索引（候选不修剪）：每个音节桶里恰好一个字的条目，按分降序
/// （同分保持加载序）。构造引擎时调一次；学习层不在此——按有效分在
/// `single_chars` 里即时合并（学习层整体替换，不能常驻索引）。
fn index_singles(dict: &Dictionary) -> HashMap<&'static str, Vec<SingleChar>> {
    let mut singles: HashMap<&'static str, Vec<SingleChar>> =
        HashMap::with_capacity(dict.by_first.len());
    for (syl, entries) in &dict.by_first {
        let mut v: Vec<SingleChar> = entries
            .iter()
            .filter(|e| e.n_syl == 1 && e.word.chars().count() == 1)
            .map(|e| SingleChar {
                word: Cow::Borrowed(e.word),
                score: e.score,
                has_weight: e.weight > 0.0,
            })
            .collect();
        v.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        singles.insert(syl, v);
    }
    singles
}

/// P3-B1: 空格分隔音节串的逐音节首字母是否与缩写逐字母全等
/// （"shi jian" 的 s,j ↔ "sj"）。调用方已保证 n_syl == norm.len()。
fn initials_match(py: &str, n_syl: usize, norm: &[u8]) -> bool {
    let pb = py.as_bytes();
    let mut j = 0usize;
    for i in 0..n_syl {
        if j >= pb.len() || pb[j] != norm[i] {
            return false;
        }
        j += 1;
        while j < pb.len() && pb[j] != b' ' {
            j += 1;
        }
        while j < pb.len() && pb[j] == b' ' {
            j += 1;
        }
    }
    j == pb.len()
}

/// 输入规范化：小写、ü→v、只保留 ASCII 字母（撇号在此被滤掉——组合态
/// 保留撇号靠 `prepare` 单独走 cleaned 通道，不靠本函数）。
/// M3 的增强判定/缓存键也用它（与 query 路径一致）。
pub fn normalize(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| if c == 'ü' { 'v' } else { c })
        .filter(|c| c.is_ascii_alphabetic())
        .collect()
}

/// 剥掉串内全部撇号（master 同款 API，2026-11-20 合并吸收）。缓存键口径：
/// `xi'an` 与 `xian` 归一。学习键是另一口径——observe 的 canonical_input
/// 与 learn/sync 的 learn_key 自 2026-12-09 起保留撇号（墙是语义，拍平会
/// 让墙后学习失活）。
pub fn strip_apostrophes(s: &str) -> String {
    s.chars().filter(|c| *c != '\'').collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict::{DictEntry, Dictionary};
    use std::collections::HashMap;

    /// S1: explain 反查候选文本的词级切分（词字节区间 + 音节序号区间）。
    #[test]
    fn explain_recovers_word_spans() {
        let e = engine(&[
            ("今天", "jin tian", 50_000.0),
            ("天气", "tian qi", 60_000.0),
            ("今", "jin", 90_000.0),
            ("天", "tian", 80_000.0),
            ("气", "qi", 30_000.0),
            ("时间", "shi jian", 169_881.0),
        ]);
        // 多词组合：今天+天气（长词优先，不拆成 今+天天?+气）
        let spans = e.explain("jintiantianqi", "今天天气").unwrap();
        assert_eq!(spans.len(), 2, "{spans:?}");
        assert_eq!(&"今天天气"[spans[0].byte_start..spans[0].byte_end], "今天");
        assert_eq!(&"今天天气"[spans[1].byte_start..spans[1].byte_end], "天气");
        assert_eq!((spans[0].syl_start, spans[0].syl_end), (0, 2));
        assert_eq!((spans[1].syl_start, spans[1].syl_end), (2, 4));
        // 整词单片段
        let spans = e.explain("shijian", "时间").unwrap();
        assert_eq!(spans.len(), 1);
        assert_eq!((spans[0].syl_start, spans[0].syl_end), (0, 2));
        // 文本无法被词库覆盖（多出的字）→ None（重排侧得 0 分，静默不提升）
        assert_eq!(e.explain("shijian", "时间啊"), None);
        assert_eq!(e.explain("shijian", "事件啊呀"), None);
        // 空输入防御
        assert_eq!(e.explain("", "时间"), None);
        assert_eq!(e.explain("shijian", ""), None);
    }


    /// 构造小型词库 + 引擎。语料总权重由词条权重求和得出（与真实加载一致）。
    fn engine(entries: &[(&'static str, &'static str, f64)]) -> Engine {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut weight_sum = 0.0;
        let mut total = 0usize;
        for (w, p, wt) in entries {
            let first = p.split(' ').next().unwrap();
            weight_sum += wt;
            by_first.entry(first).or_default().push(DictEntry::new(w, p, *wt));
            total += 1;
        }
        let dict = Dictionary { by_first, total, weight_sum };
        Engine {
            singles: index_singles(&dict),
            dict,
            ln_corpus: (weight_sum + 1.0).ln(),
            learned: RwLock::new(Arc::new(LearnedDict::default())),
            quality: QualityConfig::default(),
            input: RwLock::new(InputCfg::default()),
        }
    }

    fn first(engine: &Engine, input: &str) -> String {
        engine.query(input, 5).first().map(|c| c.text.clone()).unwrap_or_default()
    }

    // ===== A17 长词前缀联想（2026-12-06）=====

    /// 诗句夹具：整句 + 组成词 + 单字，权重仿真实词库量级（单字百万级、
    /// 二字词万级——单字对多字词的碾压正是联想要治的切分乱象）。
    fn engine_poetry() -> Engine {
        engine(&[
            ("坐看天外云卷云舒", "zuo kan tian wai yun juan yun shu", 20_000.0),
            ("云卷云舒", "yun juan yun shu", 15_285.0),
            ("天外", "tian wai", 25_510.0),
            ("坐看", "zuo kan", 50_000.0),
            ("坐", "zuo", 1_106_273.0),
            ("看", "kan", 8_030_267.0),
            ("天", "tian", 6_797_499.0),
            ("外", "wai", 2_334_449.0),
            ("云", "yun", 1_205_872.0),
            ("卷", "juan", 419_864.0),
            ("舒", "shu", 15_926.0),
            ("运输", "yun shu", 500_362.0),
            ("看天", "kan tian", 12_850.0),
            ("外运", "wai yun", 29_065.0),
        ])
    }

    /// A17 主场景：输入整句前缀（词条多出完整音节）→ 整句进候选；
    /// 词库层精确命中（坐看天外）恒排首位（A15 钉子），联想句为组合层
    /// 首位；逐字乱切组合被联想句压下。
    #[test]
    fn assoc_poetry_prefix_reaches_full_idiom() {
        let e = engine_poetry();
        let cands = e.query("zuokantianwai", 10);
        let texts: Vec<&str> = cands.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts[0], "坐看天外", "词库层精确命中恒首位: {texts:?}");
        assert_eq!(
            texts.iter().position(|t| *t == "坐看天外云卷云舒"),
            Some(1),
            "联想整句应为组合层首位（总第2）: {texts:?}"
        );
        assert!(
            texts.iter().position(|t| t.contains("运输")).map_or(true, |p| p > 1),
            "逐字乱切组合不得越过联想句: {texts:?}"
        );
    }

    /// 学习句联想：个人打过的整句（学习层）在前缀输入下可达——主人例子
    /// 的主路径（词库无整句、纯靠学习层）。
    #[test]
    fn assoc_learned_sentence_on_prefix() {
        let e = engine_poetry();
        e.set_learned(
            &[(
                "坐看天外云卷云舒".to_string(),
                "zuo kan tian wai yun juan yun shu".to_string(),
                2,
            )],
            100_000.0,
        );
        let cands = e.query("zuokantianwai", 10);
        let texts: Vec<&str> = cands.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts[0], "坐看天外");
        assert_eq!(
            texts.iter().position(|t| *t == "坐看天外云卷云舒"),
            Some(1),
            "学习层整句联想应为组合层首位: {texts:?}"
        );
    }

    /// 歧义钉子：撇号显式切分（xi'an = xi|an）不触发整串联想——联想边
    /// 会把墙含在内部，有墙直接不触发；无撇号 xian 单音节读法正常联想；
    /// 「西安」精确命中与既有末音节补全机制不受影响。
    #[test]
    fn assoc_respects_apostrophe_walls() {
        let e = engine(&[
            ("先夺", "xian duo", 50_000.0),
            ("夺", "duo", 60_000.0),
            ("西安", "xi an", 200_000.0),
            ("安", "an", 40_007.0),
            ("西", "xi", 300_000.0),
        ]);
        let c = e.query("xian", 10);
        assert!(
            c.iter().any(|x| x.text == "先夺"),
            "xian 单音节读法应联想「先夺」: {:?}",
            c.iter().map(|x| &x.text).collect::<Vec<_>>()
        );
        let c = e.query("xi'an", 10);
        let texts: Vec<&str> = c.iter().map(|x| x.text.as_str()).collect();
        assert!(texts.contains(&"西安"), "xi'an 精确命中不受影响: {texts:?}");
        assert!(
            !texts.contains(&"先夺"),
            "xi'an 显式切分不得整串联想「先夺」: {texts:?}"
        );
    }

    /// 跨边界假前缀钉子：输入末字节不在词条音节边界上时不联想——
    /// 「xi an ren」词条不被「xianren」（按 xian|ren 的读法）误联想；
    /// 打到末音节一半（xiandre）时走既有 partial 补全，联想不重叠。
    #[test]
    fn assoc_no_cross_boundary_pseudoprefix() {
        let e = engine(&[
            ("西安人", "xi an ren", 100_000.0),
            ("先人", "xian ren", 80_000.0),
            ("西", "xi", 300_000.0),
            ("安", "an", 40_007.0),
            ("人", "ren", 900_000.0),
            ("先", "xian", 150_000.0),
        ]);
        // xianren 按 xian|ren 读法命中「先人」精确；按 xi|an|ren 读法命中
        // 「西安人」精确——两条都是既有精确边，联想均不得制造假前缀副本。
        let c = e.query("xianren", 10);
        let texts: Vec<&str> = c.iter().map(|x| x.text.as_str()).collect();
        assert!(texts.contains(&"先人") || texts.contains(&"西安人"), "{texts:?}");
        // 「先人」py="xian ren"：xianren 末字节恰在其音节边界 → 若按
        // xian|ren 读法其实没有缺失音节（精确命中），联想不应再出一条
        // 「先人」；「西安人」的 xi|an|ren 读法同理精确。断言两者在候选
        // 中各只出现一次（重复=联想边误建）。
        assert_eq!(texts.iter().filter(|t| **t == "先人").count(), 1, "{texts:?}");
        assert_eq!(texts.iter().filter(|t| **t == "西安人").count(), 1, "{texts:?}");
    }

    /// 短输入压制：ni 首位=高频单字「你」，联想长词被「缺失惩罚+组合层
    /// 相对截尾」压出首屏——打长了才联想，单字/双字输入体验不变。
    #[test]
    fn assoc_short_input_stays_single_char() {
        let e = engine(&[
            ("你", "ni", 3_000_000.0),
            ("呢", "ni", 800_000.0),
            ("泥", "ni", 100_000.0),
            ("逆", "ni", 90_000.0),
            ("你好吗", "ni hao ma", 10_001.0),
            ("好", "hao", 2_500_000.0),
            ("吗", "ma", 400_000.0),
            ("马", "ma", 500_000.0),
        ]);
        let cands = e.query("ni", 10);
        let texts: Vec<&str> = cands.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts[0], "你", "高频单字首位不变: {texts:?}");
        assert!(
            !texts[..4.min(texts.len())].contains(&"你好吗"),
            "短输入联想不得进首屏前段: {texts:?}"
        );
    }

    /// 缺失越少越靠前：同首两音节，缺 1 音节的「你好吗」压过缺 4 音节的
    /// 长句（ASSOC_PENALTY 生效）。长句权重取高（800 万）使两者都活在
    /// 组合层相对截尾（10 nat）之内，只考排序不考截尾。
    #[test]
    fn assoc_penalty_prefers_fewer_missing() {
        let e = engine(&[
            ("你好吗", "ni hao ma", 50_000.0),
            ("你好吗风雨雷电", "ni hao ma feng yu lei dian", 8_000_000.0),
            ("你", "ni", 3_000_000.0),
            ("好", "hao", 2_500_000.0),
            ("吗", "ma", 400_000.0),
            ("风", "feng", 800_000.0),
            ("雨", "yu", 600_000.0),
            ("雷", "lei", 300_000.0),
            ("电", "dian", 700_000.0),
        ]);
        let cands = e.query("nihao", 10);
        let pos = |t: &str| cands.iter().position(|c| c.text == t);
        let (p1, p2) = (pos("你好吗"), pos("你好吗风雨雷电"));
        assert!(p1.is_some() && p2.is_some(), "两条联想均应出现: {:?}", cands.iter().map(|c| &c.text).collect::<Vec<_>>());
        assert!(p1 < p2, "缺失少的联想应排前: {:?}", cands.iter().map(|c| &c.text).collect::<Vec<_>>());
    }

    /// 联想边 topK 上限：同前缀候选词条远超 ASSOC_TOPK 时只注入 16 条
    /// （直接量 assoc_edges，不经过装配截尾的干扰）。
    #[test]
    fn assoc_topk_cap() {
        let mut entries: Vec<(&'static str, &'static str, f64)> = Vec::new();
        for i in 0..30 {
            let word: &'static str =
                Box::leak(format!("同前长词{:02}", i).into_boxed_str());
            // 词条比输入多一个完整尾音节（deng）——多出完整音节才走联想
            entries.push((word, "ni hao ma feng le deng", 500_000.0));
        }
        let e = engine(&entries);
        let p = e.prepare("nihaomafengle");
        let (segs, syl_at) = e.seg_index(&p.flat, &p.walls, crate::fuzzy::Fuzzy::off());
        let ctx = crate::dict::MatchCtx {
            segs: &segs,
            syl_at: &syl_at,
            walls: &p.walls,
            fuzzy: crate::fuzzy::Fuzzy::off(),
        };
        let edges = e.assoc_edges(&p.flat, &ctx);
        assert_eq!(edges.len(), ASSOC_TOPK, "联想边数应被 topK 截断");
        assert!(edges.iter().all(|(_, _, _, _, partial)| *partial));
    }

    /// 质量关回滚钉子：LINGXI_CAND_QUALITY=0 时联想边照常注入（功能不随
    /// 质量开关消失），纯概率序下精确组合仍排联想前（分数更高）。
    #[test]
    fn assoc_survives_quality_off() {
        let e = engine_poetry()
            .with_quality(QualityConfig { on: false, ..Default::default() });
        let cands = e.query("zuokantianwai", 10);
        let texts: Vec<&str> = cands.iter().map(|c| c.text.as_str()).collect();
        assert!(texts.contains(&"坐看天外云卷云舒"), "质量关联想仍在: {texts:?}");
        assert_eq!(texts[0], "坐看天外", "纯概率序下精确组合仍居首: {texts:?}");
    }

    /// Bug 1 + Bug 2 回归：二字词"时间"必须第一，"事件"第二；
    /// 修复前"是及"（过冲幽灵候选）、"是+及+按"（高频单字组合）会排在前面。
    #[test]
    fn shijian_beats_single_char_combo() {
        let e = engine(&[
            ("时间", "shi jian", 169_881.0),
            ("事件", "shi jian", 32_523.0),
            ("是", "shi", 1_799_848.0),
            ("及", "ji", 92_194.0),
            ("按", "an", 40_007.0),
            ("安", "an", 3_865.0),
            ("时", "shi", 287_440.0),
            ("间", "jian", 16_941.0),
        ]);
        let cands = e.query("shijian", 10);
        assert_eq!(cands[0].text, "时间");
        assert_eq!(cands[1].text, "事件", "第二名应为事件: {:?}", cands.iter().map(|c| &c.text).collect::<Vec<_>>());
        assert!(
            cands.iter().all(|c| c.text != "是及"),
            "过冲幽灵候选'是及'不应出现（Bug 1）"
        );
    }

    /// A19 句尾联想（assoc_after）：已上屏词 → 词库成组词剩余部分。
    /// 「生日」→「生日快乐」出「快乐」；非前缀词条不出；音节对齐
    /// （xi|an 词条不被 xian 单音节词前缀误配）。
    #[test]
    fn assoc_after_returns_group_word_remainder() {
        let e = engine(&[
            ("生日快乐", "sheng ri kuai le", 58_750.0),
            ("生日", "sheng ri", 412_105.0),
            ("快乐", "kuai le", 500_532.0),
            ("天外飞仙", "tian wai fei xian", 7_650.0),
            ("西安人", "xi an ren", 100_000.0),
            ("先人", "xian ren", 80_000.0),
            ("生日蛋糕", "sheng ri dan gao", 20_000.0),
        ]);
        let items = e.assoc_after("sheng ri", 8, ASSOC_MIN_WEIGHT);
        let texts: Vec<&str> = items.iter().map(|(_s, t, _, _)| t.as_str()).collect();
        assert!(
            texts.contains(&"快乐") && texts.contains(&"蛋糕"),
            "成组词剩余应出现: {texts:?}"
        );
        assert!(!texts.contains(&"生日"), "自身不该在联想里: {texts:?}");
        // 源词列正确（快乐来自词条「生日快乐」，供 assoc_next 做 A17×A19 互斥）
        let kuaile = items.iter().find(|(_s, t, _, _)| t == "快乐").unwrap();
        assert_eq!(kuaile.0, "生日快乐");
        assert_eq!(kuaile.2, "kuai le");
        // 非前缀输入无联想
        assert!(
            e.assoc_after("tian wai x", 8, ASSOC_MIN_WEIGHT).is_empty(),
            "不匹配前缀应空"
        );
        // 音节对齐：xian（单音节）不得撞 xi|an 词条——先人(xian ren) 可配，
        // 西安人(xi an ren) 不可配
        let xian = e.assoc_after("xian", 8, ASSOC_MIN_WEIGHT);
        let xt: Vec<&str> = xian.iter().map(|(_s, t, _, _)| t.as_str()).collect();
        assert!(xt.contains(&"人"), "先人剩余应出: {xt:?}");
        assert!(!xt.contains(&"安人"), "跨边界假前缀不得出: {xt:?}");
    }

    /// A19 降噪门槛（2026-12-07）：词库成组词按调用方门槛过滤——5 万档
    /// 只留强搭配（生日快乐 58750 过、生日蛋糕 2 万拦），1 万档照旧全出。
    /// 降噪只动词库层：学习词条 f64::MAX 旁路、个人邻接对走 learn 层，
    /// 均不受此门槛影响。
    #[test]
    fn assoc_after_weight_threshold_gates_dict_layer() {
        let e = engine(&[
            ("生日快乐", "sheng ri kuai le", 58_750.0),
            ("生日蛋糕", "sheng ri dan gao", 20_000.0),
        ]);
        let wide = e.assoc_after("sheng ri", 8, 10_000.0);
        let wt: Vec<&str> = wide.iter().map(|(_s, t, _, _)| t.as_str()).collect();
        assert!(wt.contains(&"快乐") && wt.contains(&"蛋糕"), "1万档全出: {wt:?}");
        let strong = e.assoc_after("sheng ri", 8, 50_000.0);
        let st: Vec<&str> = strong.iter().map(|(_s, t, _, _)| t.as_str()).collect();
        assert!(st.contains(&"快乐"), "强搭配应过 5 万档: {st:?}");
        assert!(!st.contains(&"蛋糕"), "普通词组 5 万档应拦: {st:?}");
    }

    /// #30① joined-prefix 碰撞守卫：连写前缀相等 ⇏ 分段一致——上屏
    /// 「大仙」(da|xian) 不得撞 [da][xi][an] 分段的词条（大西安的→「的」
    /// 误入联想）；同分段真延伸（大先师→「师」）照常。
    #[test]
    fn assoc_after_rejects_cross_segmentation_prefix() {
        let e = engine(&[
            ("大西安的", "da xi an de", 100_000.0),
            ("大先师", "da xian shi", 100_000.0),
        ]);
        let items = e.assoc_after("da xian", 8, ASSOC_MIN_WEIGHT);
        let texts: Vec<&str> = items.iter().map(|(_s, t, _, _)| t.as_str()).collect();
        assert!(!texts.contains(&"的"), "跨分段假前缀不得出: {texts:?}");
        assert!(texts.contains(&"师"), "同分段真延伸应出: {texts:?}");
    }

    /// #30④ 边剪枝 pos==0 豁免：>64 边竞争时 partial 全覆盖边（组合层
    /// ext1 真词延伸的原料）不得被 top-64 剪出池——fuz 断尾场景，70 个
    /// 高分单字边（consumed<len，进 rest 竞争）+ 低分真词延伸（福州）
    /// 必须存活。
    #[test]
    fn edge_prune_spares_full_coverage_partial_at_pos0() {
        // 70 个不同名的 fu 音节单字边：consumed=2<len(fuz)=3 → 不受全覆盖
        // 豁免、进 top-64 竞争；名字用「夫NN」避免生造字（机制只看 py）。
        let mut entries: Vec<(&'static str, &'static str, f64)> = Vec::new();
        for i in 1..=70usize {
            entries.push((
                Box::leak(format!("夫{i:02}").into_boxed_str()),
                "fu",
                700_000.0 - i as f64,
            ));
        }
        entries.push(("福州", "fu zhou", 1_000.0));
        let e = engine(&entries);
        let cands = e.query("fuz", 80);
        assert!(
            cands.iter().any(|c| c.text == "福州"),
            "真词延伸应活过边剪枝: {:?}",
            cands.iter().map(|c| &c.text).take(20).collect::<Vec<_>>()
        );
    }

    /// 语料分母打分：二字词赢过两个高频单字。
    #[test]
    fn word_beats_char_combo() {
        let e = engine(&[
            ("你好", "ni hao", 2_000.0),
            ("尼", "ni", 1_500.0),
            ("好", "hao", 1_200.0),
        ]);
        assert_eq!(first(&e, "nihao"), "你好");
    }

    /// 不完整音节前缀（边打边出，SPEC zhongg → zhong + g*）：
    /// 首位是只覆盖完整部分的单字"中"，且 'g' 前缀能补全出"中国"。
    #[test]
    fn partial_tail_prefix_matches() {
        let e = engine(&[
            ("中", "zhong", 500.0),
            ("国", "guo", 300.0),
            ("个", "ge", 200.0),
            ("给", "gei", 100.0),
        ]);
        let cands = e.query("zhongg", 10);
        assert!(!cands.is_empty(), "partial 输入应有候选");
        assert_eq!(cands[0].text, "中", "完整部分单字应排首位: {:?}", cands.iter().map(|c| &c.text).collect::<Vec<_>>());
        assert!(cands.iter().any(|c| c.text == "中国"), "'g'前缀应匹配出'中国'");
        assert!(cands.iter().any(|c| c.text == "中个"), "'g'前缀应匹配出'中个'");
    }

    /// 单音节输入走权重排序，大小写不敏感。
    #[test]
    fn single_syllable_weight_order() {
        let e = engine(&[
            ("绿", "lv", 3_469.0),
            ("率", "lv", 3_000.0),
            ("律", "lv", 753.0),
        ]);
        assert_eq!(first(&e, "lv"), "绿");
        assert_eq!(first(&e, "LV"), "绿", "输入应大小写不敏感");
    }

    /// partial 尾组合降级（2026-12-07 主人实机「nuanshuip→暖水平」）：
    /// 尾音节只打声母时，多单元拼字组合（暖+水平）凭高频 ln 和（学习加成
    /// 再放大，实机 diagnose 实测差 ~18 nat）能压过一切——分档后 certain
    /// （完整边）先行、ext1（单单元真词延伸）次之、phantom（多单元拼字
    /// 组合）垫底。权重取自实机 diagnose 量级；北京 5 千也要压过 北+家
    /// （百万字频对）。
    #[test]
    fn partial_tail_word_extension_beats_char_combo() {
        let e = engine(&[
            ("北京", "bei jing", 5_000.0),
            ("北", "bei", 900_000.0),
            ("京", "jing", 800_000.0),
            ("家", "jia", 1_000_000.0),
            ("水平", "shui ping", 701_164.0),
            ("暖水瓶", "nuan shui ping", 1_525.0),
            ("暖", "nuan", 155_407.0),
            ("水", "shui", 1_817_943.0),
            ("平", "ping", 400_000.0),
        ]);
        // beij：北京=单单元 partial 真词延伸（ext1，豁免修剪），北+家=
        // 多单元拼字组合（phantom）——真词延伸必须在前。
        let cands = e.query("beij", 40);
        let beij_texts: Vec<&str> = cands.iter().map(|c| c.text.as_str()).collect();
        let ext =
            beij_texts.iter().position(|t| *t == "北京").expect("北京（真词延伸）应出: {beij_texts:?}");
        let phantom =
            beij_texts.iter().position(|t| *t == "北家").expect("北家应出（垫底不剪）: {beij_texts:?}");
        assert!(ext < phantom, "真词延伸应先于拼字组合: {beij_texts:?}");
        // nuanshuip（实机原型；3 音节过冲规则挡 1 字节尾，「暖水瓶」本就
        // 不可达，组合形态即用户所见）：暖+水（cut 完整边）先于 暖+水平。
        let cands = e.query("nuanshuip", 40);
        let texts: Vec<&str> = cands.iter().map(|c| c.text.as_str()).collect();
        let cut =
            texts.iter().position(|t| *t == "暖水").expect("暖水（cut 回退）应出: {texts:?}");
        let combo =
            texts.iter().position(|t| *t == "暖水平").expect("暖水平应出（垫底不剪）: {texts:?}");
        assert!(cut < combo, "cut 回退应先于拼字组合: {texts:?}");
        // 全拼 nuanshuiping：词库整串真词命中（暖水瓶）在场 → 拼字组合整体
        // 不装配（主人拍板「暖水平不该出现」；选词通路=真词+逐字块不受影响）。
        let (dict, combos, _block, _overflow) = e.query_parts(&e.prepare("nuanshuiping"), 50);
        let dt: Vec<&str> = dict.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(dt, vec!["暖水瓶"], "词库层只收整串真词命中: {dt:?}");
        assert!(
            combos.is_empty(),
            "真词命中在场时组合层不装配（暖水平不上任何页）: {combos:?}"
        );
    }

    /// 规范化：非字母字符剔除、ü↔v 双向兼容。
    #[test]
    fn normalize_handles_v_and_noise() {
        assert_eq!(normalize("NI'Hao1"), "nihao");
        assert_eq!(normalize("nv"), "nv");
        assert_eq!(normalize("nü"), "nv");
    }

    /// 纯前缀输入（s/sh——非音节但有以其为前缀的音节）的 cut 回退不得
    /// 产出空串候选（P3-A2 候选池扩容后实测暴露；空格选空候选 = 静默上屏）。
    #[test]
    fn query_no_empty_candidates_for_prefix_input() {
        let e = engine(&[
            ("是", "shi", 1_799_848.0),
            ("上", "shang", 900_000.0),
            ("时", "shi", 287_440.0),
        ]);
        for inp in ["s", "sh", "z", "zh", "x"] {
            let cands = e.query(inp, 40);
            assert!(
                cands.iter().all(|c| !c.text.is_empty()),
                "输入 {inp:?} 的候选不得含空串: {:?}",
                cands.iter().map(|c| &c.text).collect::<Vec<_>>()
            );
        }
    }

    // ===== M4: 学习覆盖层 =====

    fn shijian_engine() -> Engine {
        engine(&[
            ("时间", "shi jian", 169_881.0),
            ("事件", "shi jian", 32_523.0),
            ("实践", "shi jian", 13_781.0),
            ("是", "shi", 1_799_848.0),
            ("及", "ji", 92_194.0),
        ])
    }

    /// 权重公式端到端（M4 决策点2 的算式钉子，权重取自真实词库）：
    /// 实践 13781 + 1×100000 = 113781 < 时间 169881（1 次不翻盘）；
    /// 13781 + 2×100000 = 213781 > 169881（2 次学习第 1 位变实践）。
    #[test]
    fn learned_two_commits_flip_ranking() {
        let e = shijian_engine();
        assert_eq!(first(&e, "shijian"), "时间");
        e.set_learned(
            &[("实践".into(), "shi jian".into(), 1)],
            100_000.0,
        );
        assert_eq!(first(&e, "shijian"), "时间", "count=1 不应翻盘");
        e.set_learned(
            &[("实践".into(), "shi jian".into(), 2)],
            100_000.0,
        );
        assert_eq!(first(&e, "shijian"), "实践", "count=2 应翻盘");
    }

    /// 学习词库里没有的词（如 AI 整句）: 直接作为新候选进入列表，
    /// 走正常排名（M4 验收#9 的引擎侧依据）。
    #[test]
    fn learned_new_word_enters_candidates() {
        let e = shijian_engine();
        e.set_learned(
            &[("时间轴事件".into(), "shi jian zhou shi jian".into(), 1)],
            100_000.0,
        );
        let cands = e.query("shijianzhoushijian", 10);
        assert!(
            cands.iter().any(|c| c.text == "时间轴事件"),
            "学习词条应出现在候选中: {:?}",
            cands.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
    }

    /// 整体替换语义: set_learned(空) 撤销全部学习（learn-clear 的引擎侧），
    /// 且两次替换不残留（对照组: 撤销 A 后 B 仍生效）。
    #[test]
    fn set_learned_replaces_wholesale() {
        let e = shijian_engine();
        e.set_learned(&[("实践".into(), "shi jian".into(), 5)], 100_000.0);
        assert_eq!(first(&e, "shijian"), "实践");
        e.set_learned(&[], 100_000.0);
        assert_eq!(first(&e, "shijian"), "时间", "清空后回到词库原排名");
        e.set_learned(&[("事件".into(), "shi jian".into(), 5)], 100_000.0);
        assert_eq!(first(&e, "shijian"), "事件", "替换后只有新条目生效");
    }

    /// 不误伤: 学习 shijian 后，其他输入的候选逐项不变。
    #[test]
    fn learned_does_not_touch_other_inputs() {
        let e = engine(&[
            ("中", "zhong", 500.0),
            ("国", "guo", 300.0),
            ("中国", "zhong guo", 280.0),
            ("时间", "shi jian", 169_881.0),
            ("实践", "shi jian", 13_781.0),
        ]);
        let before = e.query("zhongguo", 10);
        e.set_learned(&[("实践".into(), "shi jian".into(), 9)], 100_000.0);
        let after = e.query("zhongguo", 10);
        fn texts(v: &[Candidate]) -> Vec<&String> {
            v.iter().map(|c| &c.text).collect()
        }
        assert_eq!(texts(&before), texts(&after), "未学习输入排名不得变化");
    }

    /// 边打边出: 输入尾部残缺（shij）时学习词同样按末音节前缀匹配，
    /// 且在同等覆盖长度的候选（时间/事件）中排最前（短覆盖的单字路径
    /// 排序在前是既有行为，见 partial_tail_prefix_matches）。
    #[test]
    fn learned_partial_tail_match() {
        let e = shijian_engine();
        e.set_learned(&[("实践".into(), "shi jian".into(), 5)], 100_000.0);
        let cands = e.query("shij", 10);
        let texts: Vec<_> = cands.iter().map(|c| c.text.as_str()).collect();
        assert!(texts.contains(&"实践"), "残缺尾音节也应有学习词: {texts:?}");
        let pos = |w: &str| texts.iter().position(|t| *t == w).unwrap();
        assert!(pos("实践") < pos("时间"), "学习词应压过同覆盖的未学习词: {texts:?}");
    }

    /// 幂等: 同 (词,音节) 重复给入只留一条（防重复词条，验收#6 的引擎侧）。
    #[test]
    fn set_learned_idempotent_per_pair() {
        let e = shijian_engine();
        e.set_learned(
            &[
                ("实践".into(), "shi jian".into(), 3),
                ("实践".into(), "shi jian".into(), 7),
            ],
            100_000.0,
        );
        let cands = e.query("shijian", 10);
        assert_eq!(
            cands.iter().filter(|c| c.text == "实践").count(),
            1,
            "同一词条只出现一次"
        );
    }

    /// 过冲约束同口径作用于学习条目: 3+ 音节学习词末音节只打 1 字母不得命中
    /// （2026-11 修复；与 Dictionary::match_span 行为一致）。
    #[test]
    fn learned_overshoot_partial_rejected() {
        let e = engine(&[
            ("是", "shi", 1_799_848.0),
            ("佳", "jia", 92_194.0),
            ("能", "neng", 40_007.0),
        ]);
        e.set_learned(&[("是佳能".into(), "shi jia neng".into(), 5)], 100_000.0);
        let cands = e.query("shijian", 10);
        assert!(
            !cands.iter().any(|c| c.text == "是佳能"),
            "末音节 neng 只打了 n，学习词同样不得命中: {:?}",
            cands.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        assert!(e.query("shijiane", 10).iter().any(|c| c.text == "是佳能"));
    }

    // ===== P3-B1: 拼音缩写匹配（sj → 实践）=====

    fn abbrev_engine() -> Engine {
        engine(&[
            ("手机", "shou ji", 150_000.0),
            ("世界", "shi jie", 80_000.0),
            ("时间", "shi jian", 169_881.0),
            ("实践", "shi jian", 13_781.0),
            ("事件", "shi jian", 32_523.0),
            ("是", "shi", 1_799_848.0),
            ("萨", "sa", 20_000.0),
            ("塞", "sai", 15_000.0),
            ("思安", "si an", 40_000.0),
        ])
    }

    /// sj 命中 2 音节词、按权重降序；1/3 音节词（音节数≠字母数）不混入。
    #[test]
    fn abbrev_matches_initials_by_weight() {
        let e = abbrev_engine();
        let texts: Vec<String> =
            e.query("sj", 10).into_iter().map(|c| c.text).collect();
        assert_eq!(texts, vec!["时间", "手机", "世界", "事件", "实践"],
            "权重降序: 时间169881 手机150000 世界80000 事件32523 实践13781");
        // 越界的缩写长度无候选（1 字母≠2 音节词、3 字母无 i 音节初始）
        let texts = e.query("sja", 10);
        assert!(texts.iter().all(|c| c.text != "手机"), "sja 不应命中缩写");
    }

    /// 全拼候选恒排在缩写之前（sa: 全拼单字+部分匹配在前、缩写'思安'补位在后）。
    #[test]
    fn abbrev_appends_after_full_py() {
        let e = abbrev_engine();
        let texts: Vec<String> = e.query("sa", 10).into_iter().map(|c| c.text).collect();
        let pos = |w: &str| texts.iter().position(|t| t == w);
        assert!(pos("思安").is_some(), "缩写应补位: {texts:?}");
        assert!(pos("萨").is_some() && pos("萨").unwrap() < pos("思安").unwrap(),
            "全拼单字'萨'必须排在缩写'思安'之前: {texts:?}");
    }

    /// 全拼优先于缩写（zhongg 交互）: 尾部残缺时全拼结果在前、不受缩写影响。
    #[test]
    fn zhongg_full_py_priority_unchanged() {
        let e = engine(&[
            ("中", "zhong", 500.0),
            ("国", "guo", 300.0),
            ("个", "ge", 200.0),
            ("中国", "zhong guo", 280.0),
            ("实践", "shi jian", 13_781.0),
        ]);
        let texts: Vec<String> = e.query("zhongg", 10).into_iter().map(|c| c.text).collect();
        assert_eq!(texts.first().map(String::as_str), Some("中"), "首位仍=中");
        assert!(texts.contains(&"中国".to_string()));
    }

    /// 不误伤: 全拼充足（≥limit）时结果与缩写无关；shijian 排序不变。
    #[test]
    fn full_py_results_unchanged_by_abbrev() {
        let e = shijian_engine();
        let cands: Vec<String> = e.query("shijian", 10).into_iter().map(|c| c.text).collect();
        // shijian=7 字母: 无 7 音节词可缩写命中 → 排名与 M4 时代一致
        assert_eq!(&cands[..3], &["时间".to_string(), "事件".to_string(), "实践".to_string()][..]);
        // 7 音节缩写即便存在也不插队: 全拼候选不足时才补位且只在尾部
        let e2 = abbrev_engine();
        let texts: Vec<String> = e2.query("shijian", 10).into_iter().map(|c| c.text).collect();
        assert_eq!(&texts[..3], &["时间".to_string(), "事件".to_string(), "实践".to_string()][..]);
    }

    /// 歧义单字母（x）: 全拼尾前缀单字与 1 音节缩写是同一集合 → 去重后不增不乱。
    #[test]
    fn single_letter_ambiguous_input() {
        let e = engine(&[
            ("想", "xiang", 100_000.0),
            ("下", "xia", 90_000.0),
            ("小", "xiao", 80_000.0),
            ("希望", "xi wang", 70_000.0), // 首字母 x 但 2 音节: 不得进 "x" 的缩写
        ]);
        let texts: Vec<String> = e.query("x", 10).into_iter().map(|c| c.text).collect();
        assert!(texts.contains(&"想".to_string()) && texts.contains(&"下".to_string()));
        assert!(!texts.contains(&"希望".to_string()), "2 音节词不得被单字母缩写命中: {texts:?}");
        assert_eq!(texts.len(), texts.iter().collect::<std::collections::HashSet<_>>().len(),
            "无重复候选: {texts:?}");
    }

    /// 学习条目同口径可被缩写命中，且按有效权重参与排序。
    #[test]
    fn learned_entries_abbrev_reachable() {
        let e = engine(&[
            ("时间", "shi jian", 169_881.0),
            ("实践", "shi jian", 13_781.0),
            ("世界", "shi jie", 80_000.0),
        ]);
        let before = e.query("sj", 10);
        assert!(before.iter().any(|c| c.text == "时间"));
        e.set_learned(&[("实践".into(), "shi jian".into(), 3)], 100_000.0);
        let after: Vec<String> = e.query("sj", 10).into_iter().map(|c| c.text).collect();
        assert_eq!(after.first().map(String::as_str), Some("实践"),
            "学习后的实践（13781+3×100000）应排缩写区首位: {after:?}");
    }

    // ===== §3.3 候选质量（ROADMAP #8）=====

    /// 还原真实词库的语料规模（权重总和 ≈2.43e8，diagnose 实测）：单字组合
    /// vs 真词的反转幅度取决于语料分母，垫背词拼音与用例输入不相交、只抬
    /// 分母。是的权重取学习后形态（+1×10^5，对应真实状态文件）。
    fn quality_engine() -> Engine {
        engine(&[
            ("垫背", "dian bei", 241_583_283.0),
            ("是", "shi", 1_899_848.0),
            ("时", "shi", 287_440.0),
            ("加", "jia", 33_613.0),
            ("家", "jia", 29_921.0),
            ("价", "jia", 3_402.0),
            ("施加", "shi jia", 1_702.0),
            ("十佳", "shi jia", 252.0),
        ])
    }

    /// 方案 B：双单字组合（是+加）在纯概率下压过真词十佳（实测差 0.03 nat），
    /// n_single≥2 惩罚把它压到真词之后；质量关时保持旧序（回滚钉子）。
    #[test]
    fn quality_penalty_demotes_double_single_combo() {
        let off = quality_engine()
            .with_quality(QualityConfig { on: false, ..QualityConfig::default() })
            .query("shijia", 10);
        let pos = |v: &[Candidate], w: &str| {
            v.iter().position(|c| c.text == w).unwrap_or_else(|| panic!("{w} 不在候选: {v:?}"))
        };
        assert!(
            pos(&off, "是加") < pos(&off, "十佳"),
            "质量关(回滚): 旧序反转应保留（基线钉子）: {:?}",
            off.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        let on = quality_engine().query("shijia", 10);
        assert!(
            on.iter().any(|c| c.text == "十佳") && on.iter().all(|c| c.text != "是加"),
            "质量开: 真词十佳在场，双单字拼凑（是加）不装配（A15 补强，真词命中在场）: {:?}",
            on.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
    }

    // ===== 前缀候选（逐字/分词确认，2026-11-26）=====

    /// 前缀块的紧凑形态："文本:raw_len" 逐条。
    fn prefix_texts(e: &Engine, input: &str) -> Vec<String> {
        e.query_parts(&e.prepare(input), 50)
            .2
            .iter()
            .map(|c| format!("{}:{}", c.text, c.raw_len))
            .collect()
    }

    /// 名字类输入：整串池全是单字拼凑的垃圾，前缀块给出首音节全部单字
    /// （按权重，学习提权生效），`raw_len` = 首音节字母数；首音节之后的
    /// 纯词前缀（朱元）跟在单字后面；整串候选与 `query_prepared` 逐项一致；
    /// 单音节输入无前缀块。
    #[test]
    fn prefix_block_gives_first_syllable_chars() {
        let e = engine(&[
            ("猪", "zhu", 213_000.0),
            ("珠", "zhu", 95_000.0),
            ("株", "zhu", 61_000.0),
            ("朱", "zhu", 9_000.0),
            ("朱元", "zhu yuan", 22_000.0),
            ("元", "yuan", 800_000.0),
            ("张", "zhang", 7_000_000.0),
            ("圆", "yuan", 400_000.0),
            ("璋", "zhang", 50_000.0),
        ]);
        let p = e.prepare("zhuyuanzhang");
        let (full, combos, _b, _o) = e.query_parts(&p, 50);
        let plain: Vec<String> = e.query_prepared(&p, 50).into_iter().map(|c| c.text).collect();
        let merged_texts: Vec<String> = full
            .iter()
            .chain(combos.iter())
            .map(|c| c.text.as_str().to_string())
            .collect();
        assert_eq!(
            merged_texts,
            plain,
            "整串候选（词库层+组合层）与 query_prepared 逐项一致"
        );
        assert!(
            full.iter().all(|c| c.text.chars().count() == 3),
            "整串池里没有可选的单字: {full:?}"
        );
        assert_eq!(
            prefix_texts(&e, "zhuyuanzhang"),
            vec!["猪:3", "珠:3", "株:3", "朱:3", "朱元:7"]
        );
        // 学习提权：朱 count=3 → 9000 + 3×10^5，排到首音节组最前
        e.set_learned(&[("朱".into(), "zhu".into(), 3)], 100_000.0);
        assert_eq!(prefix_texts(&e, "zhuyuanzhang")[0], "朱:3");
        // 单音节输入：无前缀块
        assert!(e.query_parts(&e.prepare("zhu"), 50).2.is_empty());
    }

    /// 首音节多切法：最长切法为主组在前（tianya → tian），短切法备选组跟随
    /// （ti）——切分一贯最长匹配优先，短切法仍够得着；撇号墙内的边界出局
    /// （xi'an 只剩 xi），且 raw_len 跳过撇号（选「西」后剩余键串是 an）。
    #[test]
    fn prefix_block_longest_split_first_and_honors_walls() {
        let e = engine(&[
            ("天", "tian", 500.0),
            ("田", "tian", 300.0),
            ("提", "ti", 400.0),
            ("题", "ti", 200.0),
            ("涯", "ya", 100.0),
            ("西", "xi", 500.0),
            ("安", "an", 500.0),
            ("先", "xian", 900.0),
        ]);
        assert_eq!(prefix_texts(&e, "tianya"), vec!["天:4", "田:4", "提:2", "题:2"]);
        // 无撇号的 xian 是单音节输入：不出前缀块（短切法 xi 不冒出来）
        assert!(prefix_texts(&e, "xian").is_empty(), "单音节无前缀");
        assert_eq!(prefix_texts(&e, "xi'an"), vec!["西:3"]);
    }

    /// 纯词前缀组按「最可能成词」排序：beijingzhake 里 北京 组必须排在
    /// 更近但分数低的 北吉/北极 组之前（切分歧义下按位置排会让同音前缀
    /// 抢占前排）。
    #[test]
    fn prefix_block_ranks_word_groups_by_plausibility() {
        let e = engine(&[
            ("北京", "bei jing", 50_000.0),
            ("北吉", "bei ji", 2_500.0),
            ("北极", "bei ji", 2_000.0),
            ("北", "bei", 900.0),
            ("被", "bei", 800.0),
            ("京", "jing", 100.0),
            ("炸", "zha", 100.0),
            ("克", "ke", 100.0),
        ]);
        assert_eq!(
            prefix_texts(&e, "beijingzhake"),
            vec!["北:3", "被:3", "北京:7", "北吉:5", "北极:5"]
        );
    }

    /// 双拼：前缀块的 raw_len 是**键数**（两键一音节，撇号计入），不是全拼
    /// 字母数——前端按它切的是原始键串；前缀块只在两键组边界上取。
    #[test]
    fn prefix_block_raw_len_is_key_count_under_shuangpin() {
        let e = engine(&[
            ("北京", "bei jing", 50_000.0),
            ("北", "bei", 900.0),
            ("被", "bei", 800.0),
            ("京", "jing", 100.0),
            ("炸", "zha", 100.0),
        ]);
        e.set_input(InputCfg {
            scheme: crate::shuangpin::Scheme::Flypy,
            ..InputCfg::default()
        });
        // 小鹤：bw=bei jk=jing va=zha
        let p = e.prepare("bwjkva");
        assert_eq!(p.flat, "beijingzha");
        let (full, combos, _b, _o) = e.query_parts(&p, 50);
        let all: Vec<&str> = full
            .iter()
            .chain(combos.iter())
            .map(|c| c.text.as_str())
            .collect();
        assert!(all.contains(&"北京炸"), "{all:?}");
        assert_eq!(prefix_texts(&e, "bwjkva"), vec!["北:2", "被:2", "北京:4"]);
    }

    /// 方案 A+B 合力清长尾（真实形态: nvedai 虐待首选，虐+带/虐+代 junk
    /// 紧随其后——diagnose 实测惩罚后间隔 11.6/11.9 nat 超 T=10）：
    /// 质量开时 junk 长尾被截，质量关时保留（回滚钉子）。首选不回归。
    #[test]
    fn quality_threshold_truncates_junk_tail() {
        let off = engine(&[
            ("垫背", "dian bei", 242_296_000.0),
            ("虐", "nve", 120.0),
            ("带", "dai", 20_000.0),
            ("代", "dai", 400_000.0),
            ("虐待", "nve dai", 1_437.0),
        ])
        .with_quality(QualityConfig { on: false, ..QualityConfig::default() })
        .query("nvedai", 20);
        assert!(off.iter().any(|c| c.text == "虐待"));
        assert!(
            off.iter().any(|c| c.text == "虐带"),
            "质量关: junk 次名应保留（基线钉子）: {:?}",
            off.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        let on = engine(&[
            ("垫背", "dian bei", 242_296_000.0),
            ("虐", "nve", 120.0),
            ("带", "dai", 20_000.0),
            ("代", "dai", 400_000.0),
            ("虐待", "nve dai", 1_437.0),
        ])
        .query("nvedai", 20);
        assert_eq!(on.first().map(|c| c.text.as_str()), Some("虐待"), "首选不回归");
        assert!(
            !on.iter().any(|c| c.text == "虐带") && !on.iter().any(|c| c.text == "虐代"),
            "质量开: 惩罚+阈值应截掉 junk 长尾: {:?}",
            on.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
    }

    /// 池级豁免：纯单字输入（生僻名类，池内无任何词边路径）不罚不截，
    /// 候选与质量关时逐项相同。
    #[test]
    fn quality_skips_pure_single_char_pool() {
        let entries = &[
            ("王", "wang", 1_100_000.0),
            ("网", "wang", 900_000.0),
            ("大", "da", 900_000.0),
            ("打", "da", 800_000.0),
            ("力", "li", 400_000.0),
            ("李", "li", 350_000.0),
        ];
        let on = engine(entries).query("wangdali", 20);
        let off = engine(entries)
            .with_quality(QualityConfig { on: false, ..QualityConfig::default() })
            .query("wangdali", 20);
        fn texts(v: &[Candidate]) -> Vec<&str> {
            v.iter().map(|c| c.text.as_str()).collect()
        }
        assert_eq!(texts(&on), texts(&off), "纯单字池不受质量过滤影响");
        assert!(!on.is_empty(), "生僻名输入不得截空");
    }

    /// 边剪枝保护：恰好完整覆盖输入的全匹配边（真词）不得被 top-64 砍掉
    /// （实测 shijia 的十佳 252 分列全边最低，被剪后真词不可达）。
    /// 70 个高分单字撑爆 top-64，戏价（权重 3）是唯一精确全匹配。
    #[test]
    fn exact_full_word_survives_edge_pruning() {
        let mut entries: Vec<(&'static str, &'static str, f64)> =
            vec![("戏价", "xi jia", 3.0)];
        for i in 0..70 {
            entries.push((
                Box::leak(format!("垫{i:03}").into_boxed_str()),
                Box::leak("xi".to_string().into_boxed_str()),
                999_000.0 - i as f64,
            ));
        }
        let e = engine(&entries)
            .with_quality(QualityConfig { on: false, ..QualityConfig::default() });
        assert!(
            e.query("xijia", 10).iter().any(|c| c.text == "戏价"),
            "精确全匹配真词不得被边剪枝丢弃"
        );
    }

    // ===== 候选不修剪（FEATURES §2.1/A15，2026-12-03）=====

    fn texts(v: &[Candidate]) -> Vec<&str> {
        v.iter().map(|c| c.text.as_str()).collect()
    }

    /// 溢出段的紧凑形态（与 `prefix_texts` 同款）。
    fn overflow_texts(e: &Engine, input: &str) -> Vec<String> {
        e.query_parts(&e.prepare(input), 50)
            .3
            .iter()
            .map(|c| format!("{}:{}", c.text, c.raw_len))
            .collect()
    }

    /// A. 词库层永不被剪、整体排在组合之前。多氟多 实况（2026-12-03）：
    /// 词库里 多氟多 权重极低，排在高频单字拼凑的 多+富多 之后；误选一次
    /// 多福多 后首位抬高、相对阈值随之上移，多氟多 整词出池（整串与拆字两路
    /// 皆不可达）。现在词库词全留且在前；质量关时回滚纯概率序（回滚钉子）。
    #[test]
    fn dict_words_outrank_combos_and_survive_learned_top() {
        let entries = [
            ("多", "duo", 4_617_194.0),
            ("富多", "fu duo", 65_107.0),
            ("多福多", "duo fu duo", 100.0),
            ("多氟多", "duo fu duo", 1.0),
        ];
        let e = engine(&entries);
        assert_eq!(
            &texts(&e.query("duofuduo", 50))[..2],
            &["多福多", "多氟多"],
            "词库词在前；拼凑组合（多富多=多+富多）真词命中在场不装配（A15 补强）"
        );
        assert!(
            !texts(&e.query("duofuduo", 50)).contains(&"多富多"),
            "真词命中在场时拼字组合不上任何页: {:?}",
            texts(&e.query("duofuduo", 50))
        );
        let tiers: Vec<(String, bool)> = e
            .diagnose_paths("duofuduo", 3)
            .into_iter()
            .map(|p| (p.text, p.dict_tier))
            .collect();
        assert_eq!(
            tiers,
            vec![("多福多".into(), true), ("多氟多".into(), true)],
            "诊断同口径：拼凑组合已按 A15 补强不装配"
        );
        // 误选学习：多福多 +100000 钉死首位，多氟多 不得被阈值截掉
        e.set_learned(&[("多福多".into(), "duo fu duo".into(), 1)], 100_000.0);
        assert_eq!(
            &texts(&e.query("duofuduo", 50))[..2],
            &["多福多", "多氟多"],
            "学习首位抬高后弱词库词仍在、仍在组合之前"
        );
        // 质量关：纯概率序（拼凑组合 多富多 压过多氟多），词一条不丢、不分层
        let off = engine(&entries)
            .with_quality(QualityConfig { on: false, ..QualityConfig::default() });
        assert_eq!(
            &texts(&off.query("duofuduo", 50))[..3],
            &["多富多", "多福多", "多氟多"],
            "质量关（回滚）: 旧序保留"
        );
        assert!(off.diagnose_paths("duofuduo", 10).iter().all(|p| !p.dict_tier));
    }

    /// 补全与 cut 回退不算词库层：yix 的 医学（x 是 xue 的补全）与回退单字
    /// 一/以/医 都留在组合层、保持原分数序与阈值行为——否则补全词会跳到
    /// 回退单字前面，改掉 zhongg→中 这类边打边出输入的既有首位。
    #[test]
    fn partial_completions_and_cut_fallback_stay_in_combo_tier() {
        let e = engine(&[
            ("一", "yi", 35_278_860.0),
            ("以", "yi", 6_523_162.0),
            ("医", "yi", 448_630.0),
            ("学", "xue", 500_000.0),
            ("医学", "yi xue", 50_000.0),
        ]);
        let paths = e.diagnose_paths("yix", 50);
        assert!(paths.iter().all(|p| !p.dict_tier), "补全/回退路径不进词库层");
        assert_eq!(
            &texts(&e.query("yix", 10))[..3],
            &["一", "以", "医"],
            "回退单字保持原序在前"
        );
    }

    /// 真实读音 yi 的 60 个单字（字均取自在役词库；权重按书写顺序递减，
    /// 模拟字频序）。
    const YI_CHARS: &str = "一以已意衣亿易依义异疑议医伊移忆逸屹仪椅弈熠诣驿绎溢肄佚轶翊懿蜴弋黓姨胰夷怡贻咦\
                             颐蚁倚旖乙噫揖壹漪奕亦益宜遗翼译疫役毅邑";

    fn yi_engine() -> Engine {
        let mut entries: Vec<(&'static str, &'static str, f64)> = Vec::new();
        for (i, (b, c)) in YI_CHARS.char_indices().enumerate() {
            entries.push((&YI_CHARS[b..b + c.len_utf8()], "yi", 1_000_000.0 - i as f64 * 10_000.0));
        }
        // 在役词库里字频为 0 的生僻字（Ext-A），真实存在
        entries.push(("㐆", "yi", 0.0));
        engine(&entries)
    }

    /// B. 单音节输入 = 该音节全部单字，不受 limit 约束（从前封顶 50 个字；
    /// 在役词库 yi 共 823 个字）；字频为 0 的也在、按权重排在最后。
    #[test]
    fn single_syllable_returns_every_char_beyond_limit() {
        let e = yi_engine();
        assert_eq!(e.query("yi", 10).len(), 61, "limit=10 不截单音节的字");
        let v = e.query("yi", 50);
        assert_eq!(v.len(), 61, "limit=50 不截单音节的字");
        assert_eq!(texts(&v)[..3], ["一", "以", "已"]);
        assert_eq!(&v[59].text, "邑");
        assert_eq!(&v[60].text, "㐆", "字频 0 的排在最后、也在");
        // 单音节无前缀候选：块与溢出都空（字已全在词库层）
        let (whole, _combos, block, overflow) = e.query_parts(&e.prepare("yi"), 50);
        assert_eq!(whole.len(), 61);
        assert!(block.is_empty() && overflow.is_empty());
    }

    /// B. 逐字区全量：块不变（主音节前一页 10 条，与从前逐项一致），块外
    /// 其余**有字频**的单字进溢出，字频为 0 的不进。学习提权把字提进块里，
    /// 被顶出的块尾字顺延进溢出。字与权重取自在役词库（2026-12-04）。
    #[test]
    fn prefix_overflow_lists_remaining_weighted_singles() {
        let e = engine(&[
            ("一", "yi", 35_278_860.0),
            ("以", "yi", 6_523_162.0),
            ("已", "yi", 3_720_796.0),
            ("意", "yi", 3_668_831.0),
            ("衣", "yi", 974_727.0),
            ("亿", "yi", 843_650.0),
            ("易", "yi", 690_500.0),
            ("依", "yi", 679_811.0),
            ("义", "yi", 667_264.0),
            ("异", "yi", 605_892.0),
            ("疑", "yi", 556_639.0),
            ("议", "yi", 474_942.0),
            ("医", "yi", 448_630.0),
            ("伊", "yi", 248_425.0),
            ("移", "yi", 242_884.0),
            ("忆", "yi", 229_878.0),
            ("㐆", "yi", 0.0),
            ("生", "sheng", 100_000.0),
            ("一生", "yi sheng", 467_705.0),
            ("医生", "yi sheng", 500_449.0),
        ]);
        assert_eq!(
            &texts(&e.query("yisheng", 50))[..2],
            &["医生", "一生"],
            "整串命中的词库词在前"
        );
        assert_eq!(
            prefix_texts(&e, "yisheng"),
            vec!["一:2", "以:2", "已:2", "意:2", "衣:2", "亿:2", "易:2", "依:2", "义:2", "异:2"]
        );
        assert_eq!(
            overflow_texts(&e, "yisheng"),
            vec!["疑:2", "议:2", "医:2", "伊:2", "移:2", "忆:2"],
            "块外其余有字频单字；字频 0 的 㐆 不在"
        );
        e.set_learned(&[("伊".into(), "yi".into(), 12)], 100_000.0);
        assert_eq!(
            prefix_texts(&e, "yisheng"),
            vec!["一:2", "以:2", "已:2", "意:2", "伊:2", "衣:2", "亿:2", "易:2", "依:2", "义:2"],
            "学习提权进块"
        );
        assert_eq!(
            overflow_texts(&e, "yisheng"),
            vec!["异:2", "疑:2", "议:2", "医:2", "移:2", "忆:2"],
            "块尾的 异 顺延进溢出"
        );
    }

    /// 溢出沿用块的边界规则：撇号墙内的边界出局（xi'an 只出 xi 组，xian 的
    /// 先 不冒出来），raw_len 计入撇号。
    #[test]
    fn prefix_overflow_honors_walls() {
        let e = engine(&[
            ("洗", "xi", 2_290_306.0),
            ("西", "xi", 1_778_761.0),
            ("喜", "xi", 1_069_981.0),
            ("系", "xi", 942_245.0),
            ("息", "xi", 864_425.0),
            ("细", "xi", 618_534.0),
            ("希", "xi", 614_576.0),
            ("习", "xi", 487_160.0),
            ("吸", "xi", 431_549.0),
            ("戏", "xi", 347_524.0),
            ("惜", "xi", 271_651.0),
            ("席", "xi", 208_395.0),
            ("先", "xian", 900_000.0),
            ("安", "an", 500.0),
        ]);
        assert_eq!(
            prefix_texts(&e, "xi'an"),
            vec!["洗:3", "西:3", "喜:3", "系:3", "息:3", "细:3", "希:3", "习:3", "吸:3", "戏:3"]
        );
        assert_eq!(overflow_texts(&e, "xi'an"), vec!["惜:3", "席:3"]);
        // 无撇号的 xian 是单音节输入：块与溢出都空
        assert!(prefix_texts(&e, "xian").is_empty() && overflow_texts(&e, "xian").is_empty());
    }

    /// 多音字跨切法去重：洗 的 xian 异读（权重低）排不进 xian 组前 10、先进
    /// 溢出，xi 读音够得着 xi 组前 4——仍要进块，且块/溢出里只出现一次
    /// （实测 xianshi：从前的块里有 洗；去重若把溢出也算「已见」它会整条消失）。
    #[test]
    fn prefix_block_polyphone_in_overflow_still_reaches_block() {
        let e = engine(&[
            ("先", "xian", 1_662_684.0),
            ("现", "xian", 1_161_139.0),
            ("显", "xian", 763_327.0),
            ("线", "xian", 539_444.0),
            ("险", "xian", 386_142.0),
            ("仙", "xian", 379_429.0),
            ("咸", "xian", 330_660.0),
            ("鲜", "xian", 270_341.0),
            ("限", "xian", 222_821.0),
            ("闲", "xian", 202_953.0),
            ("洗", "xian", 2_000.0),
            ("洗", "xi", 2_290_306.0),
            ("西", "xi", 1_778_761.0),
            ("喜", "xi", 1_069_981.0),
            ("系", "xi", 942_245.0),
            ("是", "shi", 1_799_848.0),
        ]);
        assert_eq!(
            prefix_texts(&e, "xianshi"),
            vec![
                "先:4", "现:4", "显:4", "线:4", "险:4", "仙:4", "咸:4", "鲜:4", "限:4", "闲:4",
                "洗:2", "西:2", "喜:2", "系:2",
            ]
        );
        assert!(overflow_texts(&e, "xianshi").is_empty(), "洗 进了块，不再在溢出里重复");
    }

    /// 块照旧取 beam 幸存者：主切法的生僻字（nin 的 㤛䋻䚾，字频个位数）被
    /// beam 挡在块外，不得占第 2 页把备选切法的常用字（ni 的 你 尼 泥 逆）挤
    /// 下去；它们在溢出里翻得到（2026-12-04 A/B 实测 ninihao：按索引取前 10
    /// 会把 你 从第 2 位挤到第 11 位）。
    #[test]
    fn prefix_block_stays_beam_survivors_rare_chars_go_to_overflow() {
        let e = engine(&[
            ("您", "nin", 1_500_000.0),
            ("㤛", "nin", 1.0),
            ("䋻", "nin", 2.0),
            ("䚾", "nin", 3.0),
            ("你", "ni", 1_422_192.0),
            ("尼", "ni", 272_244.0),
            ("泥", "ni", 120_657.0),
            ("逆", "ni", 73_790.0),
            ("拟", "ni", 50_704.0),
            ("腻", "ni", 42_294.0),
            ("倪", "ni", 32_398.0),
            ("霓", "ni", 25_232.0),
            ("匿", "ni", 17_242.0),
            ("妮", "ni", 15_537.0),
            ("溺", "ni", 14_495.0),
            ("昵", "ni", 11_208.0),
            ("那", "n", 3_000_000.0),
            ("哪", "n", 2_900_000.0),
            ("呐", "n", 2_800_000.0),
            ("好", "hao", 100.0),
        ]);
        assert_eq!(
            prefix_texts(&e, "ninihao"),
            vec!["您:3", "你:2", "尼:2", "泥:2", "逆:2", "那:1", "哪:1", "呐:1"]
        );
        assert_eq!(
            overflow_texts(&e, "ninihao"),
            vec![
                "䚾:3", "䋻:3", "㤛:3", "拟:2", "腻:2", "倪:2", "霓:2", "匿:2", "妮:2", "溺:2", "昵:2"
            ],
            "生僻主切法单字与其余备选切法单字都在溢出里"
        );
    }

    /// 模糊音开时单字区合并等价音节（n-l：打 ni 也给 li 的字），块与溢出
    /// 都按合并后的分数排。
    #[test]
    fn prefix_overflow_merges_fuzzy_syllables() {
        let e = engine(&[
            ("你", "ni", 1_422_192.0),
            ("泥", "ni", 120_657.0),
            ("里", "li", 7_329_328.0),
            ("力", "li", 3_298_612.0),
            ("李", "li", 1_462_547.0),
            ("梨", "li", 767_900.0),
            ("丽", "li", 653_445.0),
            ("历", "li", 492_045.0),
            ("礼", "li", 456_545.0),
            ("厉", "li", 352_288.0),
            ("例", "li", 187_039.0),
            ("莉", "li", 180_099.0),
            ("好", "hao", 100.0),
        ]);
        assert_eq!(prefix_texts(&e, "nihao"), vec!["你:2", "泥:2"]);
        assert!(overflow_texts(&e, "nihao").is_empty(), "模糊音关：li 的字不出");
        e.set_input(InputCfg {
            fuzzy: crate::fuzzy::Fuzzy::parse("n-l", &mut Vec::new()),
            ..InputCfg::default()
        });
        assert_eq!(
            prefix_texts(&e, "nihao"),
            vec!["里:2", "力:2", "李:2", "你:2", "梨:2", "丽:2", "历:2", "礼:2", "厉:2", "例:2"]
        );
        assert_eq!(overflow_texts(&e, "nihao"), vec!["莉:2", "泥:2"]);
    }

    /// 双拼：溢出的 raw_len 与块同口径——**键数**（两键一音节），不是全拼
    /// 字母数。
    #[test]
    fn prefix_overflow_raw_len_is_key_count_under_shuangpin() {
        let e = engine(&[
            ("被", "bei", 2_998_064.0),
            ("备", "bei", 823_555.0),
            ("北", "bei", 718_033.0),
            ("背", "bei", 642_470.0),
            ("呗", "bei", 317_817.0),
            ("杯", "bei", 301_690.0),
            ("辈", "bei", 281_934.0),
            ("悲", "bei", 238_519.0),
            ("贝", "bei", 211_741.0),
            ("倍", "bei", 124_204.0),
            ("卑", "bei", 82_925.0),
            ("惫", "bei", 40_277.0),
            ("北京", "bei jing", 50_000.0),
            ("京", "jing", 100.0),
            ("炸", "zha", 100.0),
        ]);
        e.set_input(InputCfg {
            scheme: crate::shuangpin::Scheme::Flypy,
            ..InputCfg::default()
        });
        // 小鹤：bw=bei jk=jing va=zha
        assert_eq!(
            prefix_texts(&e, "bwjkva"),
            vec![
                "被:2", "备:2", "北:2", "背:2", "呗:2", "杯:2", "辈:2", "悲:2", "贝:2", "倍:2", "北京:4"
            ]
        );
        assert_eq!(overflow_texts(&e, "bwjkva"), vec!["卑:2", "惫:2"]);
    }
}
