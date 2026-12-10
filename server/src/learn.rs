//! M4 个人选词学习：打点、计数、持久化、重置（SPEC-M4）+ P3-B2 时间衰减。
//!
//! 数据流（决策点1b，进程内状态表 + 文件持久化）:
//!   commit(input,text) → observe() 计数+1（上限30）→ engine.set_learned 热生效
//!                      → learned.dict.yaml 原子重写（tmp+rename，计数即真源）
//!   启动 → 从 learned.dict.yaml 播种计数（P3-B2: 先按 30 天半衰期衰减）→ set_learned
//!   每 24h → decay_tick() 衰减 + 原子写回
//!   commits.log → 审计行（打字三列 ts\Tinput\Ttext；两列 ts\Ttext 为历史
//!     续写审计行格式，2026-11-28 续写撤除后绝迹、解析容忍保留），
//!     （与规格数据流图的偏差及理由见 M4-PROGRESS 偏离#1：log 做 true 源会被
//!      轮转掏空、双源播种会重复计数、learn-clear 无法持久）
//!
//! 路径（全在用户可达目录，不联网）:
//!   学习计数: $XDG_STATE_HOME/lingxi/learned.dict.yaml
//!   审计日志: $XDG_STATE_HOME/lingxi/commits.log（M2 起的既有路径）

use lingxi_core::engine::normalize;
use lingxi_core::syllables::segment;
use lingxi_core::Engine;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// 单条学习次数上限（防刷爆，到顶不再涨——不写文件、不重算权重）。
pub const MAX_COUNT: u32 = 30;
/// A18 置顶的 overrides 持久层权重：多氟多先例（1,000,000=10 个学习单元，
/// 压住误学条目的量级基准）×2——覆盖满次数 learned 置顶条目（+3,000,000
/// 服务进程内）衰减中段后的量级，且不挤占正常学习词条的排序空间
/// （学习 unit 默认 100000，正常词最高 +30 万，置顶词 200 万恒在其上）。
pub const OVERRIDE_BOOST_WEIGHT: u64 = 2_000_000;
/// commits.log 轮转阈值。
pub const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;
/// LINGXI_LEARN_UNIT 默认值（推导见 M4-PROGRESS 决策点2）。
pub const DEFAULT_UNIT: f64 = 100_000.0;
/// P3-B2: 衰减半衰期（天）。距最后更新每满 N 天 count 减半（向下取整，0 则删）。
pub const DEFAULT_DECAY_DAYS: u64 = 30;

// ===== A19 句尾联想：个人邻接对（2026-12-06）=====

/// 邻接对总条目上限（全局；满了之后已有对的计数照常累加，新 pair 丢弃——
/// 简化淘汰策略，够个人自用；数据源随 commits.log 轮转自然换血）。
pub const ASSOC_MAX_PAIRS: usize = 20_000;
/// 每个「上一词」保留的联想候选数（count 降序截断）。
pub const ASSOC_PER_PREV: usize = 8;
/// 参与查询的最低共现次数（隔夜边界等偶发相邻由它过滤）。
pub const ASSOC_MIN_COUNT: u32 = 2;
/// 播种扫描的 commits.log 尾部行数上限（新数据优先；当前 1 万行全量无压力）。
const ASSOC_SEED_TAIL_LINES: usize = 20_000;

/// 联想对黑名单 tombstone（A19 四轮，2026-12-06）：候选窗 Shift+数字 删
/// 个人联想对后落盘，防止下次启动 seed 从 commits.log 重新挖回（log 是
/// 审计流水不改写；拉黑的是「边」不是词）。行格式 prev_py\tprev_text\tnext_text。
pub fn assoc_banned_path() -> PathBuf {
    crate::paths::state_dir().join("lingxi").join("assoc_banned.tsv")
}

fn load_banned(path: &Path) -> HashSet<(String, String, String)> {
    let mut out = HashSet::new();
    if let Ok(text) = fs::read_to_string(path) {
        for line in text.lines() {
            let mut it = line.split('\t');
            match (it.next(), it.next(), it.next()) {
                (Some(a), Some(b), Some(c)) if !a.is_empty() && !b.is_empty() && !c.is_empty() => {
                    out.insert((a.to_string(), b.to_string(), c.to_string()));
                }
                _ => {}
            }
        }
    }
    out
}

/// 个人邻接对表：(上一词连写拼音, 上一词) → [(下一词, 下一词连写拼音, 次数)]，
/// 次数降序。数据双轨：Learner::observe 增量（进程内相邻学习 commit）+
/// Learner::new 播种（commits.log 尾部相邻有效行对，正序）。中文输入场景
/// 里 log 相邻两行即连续上屏，不加时间窗——跨会话边界的偶发相邻由
/// ASSOC_MIN_COUNT 阈值过滤。
#[derive(Default)]
pub struct AssocPairs {
    map: HashMap<(String, String), Vec<(String, String, u32)>>,
    banned: HashSet<(String, String, String)>,
    total: usize,
}

impl AssocPairs {
    /// 记一对相邻上屏。prev/next 键口径均为 (canonical 连写, 词文本)；
    /// 值按文档口径存 (词, 拼音, 次数)。**踩坑（2026-12-06 二轮）**：首版
    /// 存成 (拼音, 词, 次数)，protocol 端按 (词, 拼音) 解——个人层候选
    /// 整体字段的词/拼音颠倒，主人实机撞上（打完「打」出
    /// "zuokantianwaiyunjuanyunshu"、打完「生日」出 "kuaile"）；E2E 没逮住
    /// 是因为隔离环境无 count≥2 的个人对，全走成组词层（顺序正确）。
    fn observe(&mut self, prev: &(String, String), next: &(String, String)) {
        if prev == next {
            return; // 同词连续上屏（如「谢谢」链选）不成对
        }
        // 非中文词不成对（防御）：A20 英文上屏行/历史坏行的 text 会被
        // seed 原样带进表——不挡就成了联想窗里的裸拼音候选。
        if !next.1.chars().any(is_cjk) {
            return;
        }
        // 黑名单边不成对（候选窗删过的联想不再挖回）
        if self
            .banned
            .contains(&(prev.0.clone(), prev.1.clone(), next.1.clone()))
        {
            return;
        }
        let v = self.map.entry(prev.clone()).or_default();
        if let Some(e) = v.iter_mut().find(|(t, _, _)| t == &next.1) {
            e.2 = e.2.saturating_add(1);
        } else {
            if self.total >= ASSOC_MAX_PAIRS {
                return;
            }
            v.push((next.1.clone(), next.0.clone(), 1));
            self.total += 1;
        }
        v.sort_by(|a, b| b.2.cmp(&a.2));
        v.truncate(ASSOC_PER_PREV);
    }

    /// 查询联想候选（count ≥ 阈值，次数降序）。
    fn query(&self, prev_py_joined: &str, prev_text: &str) -> Vec<(String, String, u32)> {
        self.map
            .get(&(prev_py_joined.to_string(), prev_text.to_string()))
            .map(|v| {
                v.iter()
                    .filter(|(_, _, c)| *c >= ASSOC_MIN_COUNT)
                    .take(ASSOC_PER_PREV)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// learn-clear 同步清空（log 行已 strip，内存表不再保留历史联想）。
    /// 黑名单保留——删过的联想不因清学习而复活。
    fn clear_all(&mut self) {
        self.map.clear();
        self.total = 0;
    }

    /// 删一条联想边（候选窗 Shift+数字，A19 四轮）：进黑名单 + 从内存表
    /// 移除。返回是否确有此边（词库成组词条目不在个人表，返回 false 由
    /// 前端提示「不可删」）。黑名单落盘由 Learner::assoc_remove 负责。
    fn remove_edge(&mut self, prev: &(String, String), next_text: &str) -> bool {
        self.banned
            .insert((prev.0.clone(), prev.1.clone(), next_text.to_string()));
        let Some(v) = self.map.get_mut(prev) else {
            return false;
        };
        let Some(pos) = v.iter().position(|(t, _, _)| t == next_text) else {
            return false;
        };
        v.remove(pos);
        self.total = self.total.saturating_sub(1);
        true
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    /// 学习计数文件（真源）。
    pub learned_path: PathBuf,
    /// 上屏审计日志（追加 + 轮转）。
    pub log_path: PathBuf,
    /// 权重公式单元。
    pub unit: f64,
    pub max_log_bytes: u64,
    /// P3-B2: 半衰期天数；0 = 关闭衰减。
    pub decay_days: u64,
}

impl Config {
    /// 与 core::config 同一套路径规则（M2 决策：仓库移动不失效）。
    /// 状态目录平台化见 paths.rs（unix XDG 行为不变）。
    /// `LINGXI_LEARNED_PATH` / `LINGXI_LOG_PATH` 覆盖两个文件路径
    /// （E2E 测试隔离用，ROADMAP §3.1；CLI 离线子命令同享，进程 env 一致即可）。
    pub fn from_env() -> Config {
        let learned_path = std::env::var_os("LINGXI_LEARNED_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                // 学习文件归 XDG 状态目录（换机/移动仓库不丢）。
                crate::paths::state_dir().join("lingxi").join("learned.dict.yaml")
            });
        let log_path = std::env::var_os("LINGXI_LOG_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                crate::paths::state_dir().join("lingxi").join("commits.log")
            });
        let unit = std::env::var("LINGXI_LEARN_UNIT")
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|u| *u > 0.0)
            .unwrap_or(DEFAULT_UNIT);
        let decay_days = std::env::var("LINGXI_DECAY_HALFLIFE_DAYS")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(DEFAULT_DECAY_DAYS);
        Config { learned_path, log_path, unit, max_log_bytes: MAX_LOG_BYTES, decay_days }
    }
}

/// (规范化拼音, 词) → (次数, 最后更新日[unix 天])。
pub type Counts = HashMap<(String, String), (u32, i64)>;

pub struct Learner {
    engine: Arc<Engine>,
    cfg: Config,
    counts: Mutex<Counts>,
    /// A19 句尾联想的个人邻接对表（启动播种 + observe 增量）。
    assoc: Mutex<AssocPairs>,
    /// 进程内上一条学习 commit（canonical 连写, 词）——observe 增量成对用。
    last_commit: Mutex<Option<(String, String)>>,
    /// 播种时学习文件读取失败（非缺失，如被占用/权限）。置位后拒绝一切
    /// 覆盖写：空内存态若照常写盘会把既有学习数据整个盖掉（2026-12-09
    /// 复核 P2 数据丢失路径）。内存学习照常生效，重启后再试。
    read_broken: AtomicBool,
}

impl Learner {
    /// 构造并从 learned.dict.yaml 播种（重启不丢；P3-B2: 先衰减再播种）。
    /// 文件缺失 = 全新状态。
    pub fn new(engine: Arc<Engine>, cfg: Config) -> Learner {
        let l = Learner {
            engine,
            counts: Mutex::new(HashMap::new()),
            cfg,
            assoc: Mutex::new(AssocPairs::default()),
            last_commit: Mutex::new(None),
            read_broken: AtomicBool::new(false),
        };
        l.seed_assoc(); // A19: 邻接对播种（learned 播种 seed() 在下方照旧）
        l.seed();
        l
    }

    fn seed(&self) {
        match read_learned(&self.cfg.learned_path) {
            Ok(entries) => {
                let today = today_days();
                let mut counts = self.counts.lock().unwrap();
                counts.clear();
                for (text, py, c, day) in &entries {
                    counts.insert((learn_key(py), text.clone()), (*c, *day));
                }
                let changed = self.apply_decay_locked(&mut counts, today);
                if changed {
                    let decayed = dated_entries_of(&counts);
                    if self.can_persist() {
                        if let Err(e) = write_learned(&self.cfg.learned_path, &decayed) {
                            eprintln!("lingxi-server: 衰减写回失败（{e}）——内存已生效");
                        } else {
                            eprintln!(
                                "lingxi-server: 播种时按 {} 天半衰期衰减（{} → {} 条）",
                                self.cfg.decay_days,
                                entries.len(),
                                decayed.len()
                            );
                        }
                    }
                }
                let effective = entries_of(&counts);
                self.engine.set_learned(&effective, self.cfg.unit);
                if !effective.is_empty() {
                    eprintln!("lingxi-server: 个人学习播种 {} 条", effective.len());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                eprintln!(
                    "lingxi-server: 学习文件读取失败（{e}），按空学习状态启动；\
                     本进程拒绝覆盖写学习文件以防数据被清"
                );
                self.read_broken.store(true, Ordering::Relaxed);
            }
        }
    }

    /// P3-B2: 就地衰减（锁内调用）。每满 decay_days 天 count 减半（向下取整），
    /// 0 则删除条目。decay_days=0（关闭）或无变化返回 false。
    /// 返回是否发生衰减（需要写回文件）。
    fn apply_decay_locked(&self, counts: &mut Counts, today: i64) -> bool {
        decay_counts_inplace(counts, today, self.cfg.decay_days as i64)
    }

    /// P3-B2: 每 24h 定时调用（server 后台线程）。有衰减才写回文件。
    pub fn decay_tick(&self) {
        let today = today_days();
        let mut counts = self.counts.lock().unwrap();
        if self.apply_decay_locked(&mut counts, today) {
            self.engine.set_learned(&entries_of(&counts), self.cfg.unit);
            let entries = dated_entries_of(&counts);
            drop(counts);
            if self.can_persist() {
                if let Err(e) = write_learned(&self.cfg.learned_path, &entries) {
                    eprintln!("lingxi-server: 衰减写回失败（{e}）——内存已生效");
                } else {
                    eprintln!("lingxi-server: 学习按 {} 天半衰期衰减并写回", self.cfg.decay_days);
                }
            }
        }
    }

    /// 学习文件是否允许覆盖写（播种读失败态下拒绝——见 read_broken）。
    fn can_persist(&self) -> bool {
        !self.read_broken.load(Ordering::Relaxed)
    }

    /// 记一次上屏。过滤（规格定死）: input 非空、text 含 CJK、input 完整可切分。
    /// R9: 学习键走 Engine::canonical_input——双拼原始键解码为全拼
    /// （"nihk"→"nihao"），撇号分段保留（"xi'an"→"xi'an"，西安的拼音
    /// 重导出为 "xi an" 而非误学 "xian"）；无撇号全拼行为不变（恒等）。
    /// 返回计数是否变化（到顶/被过滤返回 false，不产生 IO）。
    pub fn observe(&self, input: &str, text: &str) -> bool {
        let Some(norm) = self.engine.canonical_input(input) else {
            return false; // 空输入/双拼非法键组/撇号分段不可切分——跳过学习
        };
        if text.is_empty() {
            return false;
        }
        if !text.chars().any(is_cjk) {
            return false;
        }
        let today = today_days();
        let mut counts = self.counts.lock().unwrap();
        let e = counts.entry((norm.clone(), text.to_string())).or_insert((0, today));
        if e.0 >= MAX_COUNT {
            return false;
        }
        e.0 += 1;
        e.1 = today;
        self.engine.set_learned(&entries_of(&counts), self.cfg.unit); // 热生效（µs 级换指针）
        let entries = dated_entries_of(&counts);
        drop(counts);
        if self.can_persist() {
            if let Err(err) = write_learned(&self.cfg.learned_path, &entries) {
                eprintln!("lingxi-server: 学习文件写入失败（{err}）——内存学习仍有效");
            }
        }
        // A19 邻接对增量：「进程内上一条学习 commit → 本条」。放在计数锁
        // drop 之后（assoc/last_commit 独立锁，不嵌套）。clear 后 last_commit
        // 同步作废（log 已清，旧链失效）。
        {
            let mut last = self.last_commit.lock().unwrap();
            if let Some(prev) = last.clone() {
                self.assoc.lock().unwrap().observe(&prev, &(norm.clone(), text.to_string()));
            }
            *last = Some((norm, text.to_string()));
        }
        true
    }

    /// 一键清空（在线路径）: 内存计数 + 引擎覆盖层 + 学习文件 + log 学习行。
    /// 返回清掉的词条数。手工维护的 overrides.dict.yaml 不受影响
    /// （学习条目在独立文件，天然可分——决策点3）。
    pub fn clear(&self) -> usize {
        let n = { self.counts.lock().unwrap().len() };
        self.counts.lock().unwrap().clear();
        self.engine.set_learned(&[], self.cfg.unit);
        let _ = fs::remove_file(&self.cfg.learned_path);
        // 显式清空解锁覆盖写（learn-clear 是用户亲手发起的销毁动作，
        // 之后的学习从零积累，read_broken 拦截语义到此为止）
        self.read_broken.store(false, Ordering::Relaxed);
        if let Err(e) = strip_log_learn_lines(&self.cfg.log_path) {
            eprintln!("lingxi-server: 清理学习打点失败（{e}）");
        }
        // A19: log 已清，邻接对与 last_commit 同步作废（内存表重建靠后续
        // 打字增量；不保留清空前历史的联想）。
        self.assoc.lock().unwrap().clear_all();
        *self.last_commit.lock().unwrap() = None;
        n
    }

    /// A19 句尾联想查询（个人邻接层）：count≥阈值、次数降序。
    pub fn assoc_personal(&self, prev_py_joined: &str, prev_text: &str) -> Vec<(String, String, u32)> {
        self.assoc.lock().unwrap().query(prev_py_joined, prev_text)
    }

    /// A19: 上屏词键归一（canonical 连写）→ 空格分音节串（assoc_after /
    /// overrides 词条拼音格式）。归一或切分失败返回 None。
    pub fn spaced_input(&self, input: &str) -> Option<String> {
        py_column(&self.engine.canonical_input(input)?)
    }

    /// A19 四轮（2026-12-06）：候选窗删个人联想对（Shift+数字）——内存表
    /// 移边 + tombstone 落盘（下次 seed 不再挖回）。词库成组词条目不在
    /// 个人表（removed=false），前端据此提示「词库搭配不可删」。
    pub fn assoc_remove(&self, prev_py_joined: &str, prev_text: &str, next_text: &str) -> bool {
        let removed = {
            let mut assoc = self.assoc.lock().unwrap();
            assoc.remove_edge(&(prev_py_joined.to_string(), prev_text.to_string()), next_text)
        };
        if removed {
            let p = assoc_banned_path();
            if let Some(dir) = p.parent() {
                let _ = fs::create_dir_all(dir);
            }
            if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&p) {
                let _ = writeln!(f, "{prev_py_joined}\t{prev_text}\t{next_text}");
            }
        }
        removed
    }

    /// A19 播种：扫 commits.log 尾部相邻有效行对重建邻接表（Learner::new
    /// 尾部调用）。归一失败的行跳过且不充当 prev（链在坏行处断开）。
    fn seed_assoc(&self) {
        let Ok(content) = fs::read_to_string(&self.cfg.log_path) else {
            return;
        };
        let lines: Vec<&str> = content.lines().collect();
        let start = lines.len().saturating_sub(ASSOC_SEED_TAIL_LINES);
        let mut assoc = self.assoc.lock().unwrap();
        assoc.banned = load_banned(&assoc_banned_path()); // 删过的边不再挖回
        let mut prev: Option<(String, String)> = None;
        for line in &lines[start..] {
            let Some(ll) = parse_log_line(line) else { continue };
            let Some(input) = ll.input else { continue };
            let Some(norm) = self.engine.canonical_input(&input) else { continue };
            let cur = (norm, ll.text);
            if let Some(p) = &prev {
                assoc.observe(p, &cur);
            }
            prev = Some(cur);
        }
    }

    /// A18 删词（在线路径，2026-12-06）：删除一条学习条目——内存计数 +
    /// 引擎覆盖层热生效（µs 级换指针）+ 学习文件写回。键口径与 observe
    /// 一致（canonical_input 归一）。词库词（无学习条目）返回 false：
    /// core 词库只读，删除仅覆盖学习层（core 错词黑名单通道未立项）。
    /// 审计 log 不动（学习以 learned 文件为准，log 只是流水）。
    pub fn remove(&self, input: &str, text: &str) -> bool {
        let Some(norm) = self.engine.canonical_input(input) else {
            return false;
        };
        let mut counts = self.counts.lock().unwrap();
        if counts.remove(&(norm, text.to_string())).is_none() {
            return false;
        }
        self.engine.set_learned(&entries_of(&counts), self.cfg.unit);
        let entries = dated_entries_of(&counts);
        drop(counts);
        if self.can_persist() {
            if let Err(err) = write_learned(&self.cfg.learned_path, &entries) {
                eprintln!("lingxi-server: 删词写回失败（{err}）——内存已删");
            }
        }
        true
    }

    /// A18 置顶（在线路径，2026-12-06）：把词条提权到候选首位。两层接力——
    /// ① learned 层直写满次数（MAX_COUNT）热生效：服务进程内 µs 级换指针，
    ///   下一次 query 即见首位（有效权重=词库原权重+MAX_COUNT×unit）；
    /// ② overrides 持久层（override_write_target()）：server 重启后由词库
    ///   加载接管恒定碾压——learned 置顶条目随半衰期衰减无妨。同词条已有
    ///   overrides 条目时权重取 max（不降手工维护值；多氟多先例=1,000,000）。
    /// 返回 Ok(持久层是否为新建文件)。Err=输入无法归一化（不落任何层）。
    pub fn boost(&self, input: &str, text: &str) -> Result<bool, String> {
        let Some(norm) = self.engine.canonical_input(input) else {
            return Err(format!("无法归一化输入: {input}"));
        };
        // ① learned 满次数热生效（observe 同款锁内结构，直写 MAX_COUNT）
        {
            let today = today_days();
            let mut counts = self.counts.lock().unwrap();
            counts.insert((norm.clone(), text.to_string()), (MAX_COUNT, today));
            self.engine.set_learned(&entries_of(&counts), self.cfg.unit);
            let entries = dated_entries_of(&counts);
            drop(counts);
            if self.can_persist() {
                if let Err(err) = write_learned(&self.cfg.learned_path, &entries) {
                    eprintln!("lingxi-server: 置顶 learned 写盘失败（{err}）——内存已生效");
                }
            }
        }
        // ② overrides 持久层：读现有文件→同词同音行权重取 max 替换，否则
        //   追加词条行（注释头原样保留）；不存在=写全新带头文件。
        let Some(py) = py_column(&norm) else {
            return Err(format!("拼音不可切分: {norm}"));
        };
        let path = lingxi_core::config::override_write_target();
        let new_weight = crate::learn::OVERRIDE_BOOST_WEIGHT;
        let entry_line = format!("{text}\t{py}\t{new_weight}");
        let head = "# 灵犀拼音 — 个人词频覆盖（候选窗 Ctrl+数字 置顶自动写入，\n\
                    #  与项目级 data/overrides.dict.yaml 合并加载，本文件优先）\n\
                    ---\nname: overrides-user\nversion: \"0.1.0\"\nsort: by_weight\n...\n";
        let mut content = match fs::read_to_string(&path) {
            Ok(c) => c,
            Err(_) => head.to_string(),
        };
        let mut replaced = false;
        let mut out: Vec<String> = Vec::new();
        for line in content.lines() {
            let mut parts = line.splitn(3, '\t');
            if let (Some(w), Some(p)) = (parts.next(), parts.next()) {
                if w == text
                    && p == py
                    && parts.next().and_then(|x| x.trim().parse::<u64>().ok()).is_some()
                {
                    out.push(entry_line.clone()); // 同词同音：置顶权重覆盖旧值
                    replaced = true;
                    continue;
                }
            }
            out.push(line.to_string());
        }
        if !replaced {
            out.push(entry_line);
        }
        content = out.join("\n");
        if !content.ends_with('\n') {
            content.push('\n');
        }
        let created = !path.exists();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&path, &content)
            .map_err(|e| format!("overrides 写盘失败 {}: {e}", path.display()))?;
        Ok(created)
    }

    /// learn-status 数据（在线路径，内存计数为准）。
    pub fn status(&self) -> Status {
        Status {
            entries: self.counts.lock().unwrap().len(),
            cap: MAX_COUNT,
            unit: self.cfg.unit,
            log_bytes: fs::metadata(&self.cfg.log_path).map(|m| m.len()).unwrap_or(0),
            log_learn_lines: count_learn_lines(&self.cfg.log_path),
        }
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Status {
    pub entries: usize,
    pub cap: u32,
    pub unit: f64,
    pub log_bytes: u64,
    pub log_learn_lines: usize,
}

fn is_cjk(c: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&c) || ('\u{3400}'..='\u{4DBF}').contains(&c)
}

/// 学习键 → 文件拼音列。R9: 学习键含撇号分段（"xi'an"）——逐段切分拼接，
/// py 串保持规范分词。
pub(crate) fn py_column(norm: &str) -> Option<String> {
    let mut syls: Vec<&str> = Vec::new();
    for part in norm.split('\'') {
        syls.extend(segment(part)?);
    }
    Some(syls.join(" "))
}

/// 由计数表导出 (词, 音节串, 次数) 列表（segment 已在 observe 时验证过）——
/// 喂 engine.set_learned。pub(crate)：sync.rs 双机合并复用同一导出口径。
pub(crate) fn entries_of(counts: &Counts) -> Vec<(String, String, u32)> {
    counts
        .iter()
        .filter_map(|((norm, text), (c, _day))| Some((text.clone(), py_column(norm)?, *c)))
        .collect()
}

/// 由计数表导出 (词, 规范键, 次数, 最后更新日) 列表——**写盘用**。
/// 拼音列自 2026-12-09 起存 canonical_input 规范键原样（撇号分段保留）：
/// seed/sync 侧 learn_key（剥空格+小写+ü→v，保留撇号）即无损还原学习键。
/// 旧版列是空格分音节串（撇号墙与自然音节边界同形，重启播种被拍平成连写，
/// "xi'an" 的墙后学习失活——P1 修复），learn_key 同样剥空格，两种口径
/// 同读无缝。引擎喂入仍走 entries_of（空格分音节，set_learned 的匹配格式）。
pub(crate) fn dated_entries_of(counts: &Counts) -> Vec<(String, String, u32, i64)> {
    counts
        .iter()
        .map(|((norm, text), (c, day))| (text.clone(), norm.clone(), *c, *day))
        .collect()
}

/// 学习键归一（单一来源，seed 播种与 sync 双机合并共用）：拼音列 → 学习键。
/// 剥空格 + 小写化 + ü→v + 剔除非拼音字符，**保留撇号**（撇号=分段墙，
/// "xi'an" 与 "xian" 各是一键，与 observe 的 canonical_input 同口径；
/// 2026-12-09 修复：旧 sync 实现 normalize+剥撇号与 observe 键漂移，墙后
/// 学习经同步/重启被拍平失活）。旧版列是空格分音节串，剥空格同样落键；
/// seed 旧实现 `py.replace(' ',"")` 原样落键，外来大写/ü 列会成永不匹配
/// 的死键（2026-12-09 复查收尾归一）。
pub(crate) fn learn_key(py_col: &str) -> String {
    py_col
        .replace(' ', "")
        .chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| if c == 'ü' { 'v' } else { c })
        .filter(|&c| c == '\'' || c.is_ascii_alphabetic())
        .collect()
}

/// 就地衰减（纯函数，Learner 与 seed_offline 共用口径）：每满 half_life 天
/// count 减半（向下取整），0 则删除条目；half_life<=0（关闭）不动。
/// 返回是否发生衰减。
fn decay_counts_inplace(counts: &mut Counts, today: i64, half_life: i64) -> bool {
    if half_life <= 0 {
        return false;
    }
    let mut changed = false;
    counts.retain(|_, (c, day)| {
        let elapsed = (today - *day).max(0);
        let periods = elapsed / half_life;
        if periods == 0 {
            return true;
        }
        changed = true;
        let decayed = *c >> periods.min(31);
        *c = decayed;
        *day = today;
        decayed > 0
    });
    changed
}

/// §3.3 诊断: 只读播种——按 Learner::new 同口径（learn_key 落键 + 内存衰减）
/// 把学习条目注入引擎，绝不写盘（诊断工具零副作用，不碰真实学习文件）。
/// 返回生效条目数。
pub fn seed_offline(engine: &Engine, cfg: &Config) -> usize {
    let Ok(entries) = read_learned(&cfg.learned_path) else {
        return 0;
    };
    let today = today_days();
    let mut counts: Counts = HashMap::new();
    for (text, py, c, day) in &entries {
        counts.insert((learn_key(py), text.clone()), (*c, *day));
    }
    decay_counts_inplace(&mut counts, today, cfg.decay_days as i64);
    let effective = entries_of(&counts);
    engine.set_learned(&effective, cfg.unit);
    effective.len()
}

// ===== 日期换算（P3-B2；零依赖，Howard Hinnant 算法）=====

/// unix 天数 → (年, 月, 日)。
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// (年, 月, 日) → unix 天数。
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64; // [0, 399]
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// 当前 UTC 日期的 unix 天数。
pub fn today_days() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64 / 86_400)
        .unwrap_or(0)
}

// ===== learned.dict.yaml 读写（计数 + 最后更新日即真源；原子写 tmp+rename）=====

const LEARNED_HEADER: &str = "\
# 灵犀拼音 — 个人选词学习（本文件由 lingxi-server 自动维护，请勿手改）
# 格式: 词<TAB>拼音(规范键，撇号=分段墙；2026-12-09 前为空格分音节，两读兼容)<TAB>次数<TAB>最后更新日(YYYY-MM-DD)
#   次数上限 30，权重=词库原权重+次数×LINGXI_LEARN_UNIT；每满半衰期天数次数减半
#   （LINGXI_DECAY_HALFLIFE_DAYS，默认 30，0=关闭）
# 一键清空: lingxi-server learn-clear
---
name: learned
version: \"0.2.0\"
sort: by_weight
...
";

/// 原子写（tmp+rename）。每条写**自己的**最后更新日——未变动条目的日期原样
/// 保留，衰减才能按各条目各自的最后更新时间推进。
pub fn write_learned(path: &Path, entries: &[(String, String, u32, i64)]) -> std::io::Result<()> {
    let mut body = String::from(LEARNED_HEADER);
    for (text, py, c, day) in entries {
        let (y, m, d) = civil_from_days(*day);
        body.push_str(text);
        body.push('\t');
        body.push_str(py);
        body.push_str(&format!("\t{c}\t{y:04}-{m:02}-{d:02}\n"));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("yaml.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path) // 同目录 rename，原子生效
}

/// 解析学习文件: 只吃 "..." 之后的行。4 列（词/拼音/次数/日期）缺一不可，
/// 非 4 列/坏日期行整行跳过（写入恒为 4 列，不做旧格式容忍）。次数越界钳到 [1,30]。
pub fn read_learned(path: &Path) -> std::io::Result<Vec<(String, String, u32, i64)>> {
    let content = fs::read_to_string(path)?;
    let mut out = Vec::new();
    let mut in_data = false;
    for line in content.lines() {
        if !in_data {
            if line.trim_end() == "..." {
                in_data = true;
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(word), Some(py), Some(cnt)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if word.is_empty() || py.is_empty() {
            continue;
        }
        let Ok(c) = cnt.trim().parse::<u32>() else { continue };
        if c == 0 {
            continue;
        }
        let Some(day) = parts.next().and_then(parse_date) else {
            continue;
        };
        out.push((word.to_string(), py.to_string(), c.min(MAX_COUNT), day));
    }
    Ok(out)
}

/// "YYYY-MM-DD" → unix 天数。坏格式/非法月日返回 None（按今日起算，不误删数据）。
fn parse_date(s: &str) -> Option<i64> {
    let mut it = s.trim().split('-');
    let y = it.next()?.parse::<i64>().ok()?;
    let m = it.next()?.parse::<u32>().ok()?;
    let d = it.next()?.parse::<u32>().ok()?;
    if it.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

// ===== commits.log：三列审计行 + 轮转 =====

/// 一行打点的解析结果（供播种过滤/learn-clear/测试共用）。
#[derive(Debug, PartialEq, Clone)]
pub struct LogLine {
    pub input: Option<String>, // None = 两列行（历史续写审计等无 input 上屏）
    pub text: String,
}

/// 三列 `ts\tinput\ttext`（打字）；两列 `ts\ttext`（无 input 上屏，跳过学习）。
pub fn parse_log_line(line: &str) -> Option<LogLine> {
    let mut parts = line.split('\t');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(_ts), Some(input), Some(text)) if !input.is_empty() && !text.is_empty() => {
            Some(LogLine { input: Some(input.to_string()), text: text.to_string() })
        }
        (Some(_ts), Some(text), None) if !text.is_empty() => {
            Some(LogLine { input: None, text: text.to_string() })
        }
        _ => None,
    }
}

/// 追加一条打点；超过阈值先轮转（rename 为 .old）。input 为 None 时写两列
/// （历史续写审计同形；现役调用方 input 恒非空——空 input 上屏被 is_voice
/// 闸门拦下）。
pub fn log_commit(cfg: &Config, input: Option<&str>, text: &str) {
    if let Err(e) = rotate_if_needed(&cfg.log_path, cfg.max_log_bytes) {
        eprintln!("lingxi-server: 打点日志轮转失败（{e}）");
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = match input {
        // win 口径：学习键走 canonical_input（撇号分段保留），日志键同样保撇号
        Some(i) if !i.is_empty() => format!("{ts}\t{}\t{text}", normalize(i)),
        _ => format!("{ts}\t{text}"),
    };
    if let Some(dir) = cfg.log_path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&cfg.log_path)
        .and_then(|mut f| writeln!(f, "{line}"));
}

fn rotate_if_needed(path: &Path, max: u64) -> std::io::Result<()> {
    let len = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if len <= max {
        return Ok(());
    }
    let old = path.with_extension("log.old");
    fs::rename(path, &old) // unix: 已存在则覆盖
}

/// learn-clear 的 log 部分: 重写日志、只保留无 input 行（历史两列审计）+ 异常行。
/// 学习行删除保证"重置可持久"——否则重启播种（若未来启用）或审计歧义。
pub fn strip_log_learn_lines(path: &Path) -> std::io::Result<()> {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let kept: Vec<&str> = content
        .lines()
        .filter(|l| match parse_log_line(l) {
            Some(ll) => ll.input.is_none(), // 两列行保留（历史续写审计）
            None => !l.trim().is_empty(),   // 异常行保留
        })
        .collect();
    if kept.len() == content.lines().count() {
        return Ok(()); // 没有学习行，不动文件
    }
    let tmp = path.with_extension("log.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        for l in &kept {
            writeln!(f, "{l}")?;
        }
        f.sync_all()?;
    }
    fs::rename(&tmp, path)
}

fn count_learn_lines(path: &Path) -> usize {
    fs::read_to_string(path)
        .map(|c| c.lines().filter(|l| matches!(parse_log_line(l), Some(ll) if ll.input.is_some())).count())
        .unwrap_or(0)
}

// ===== 离线路径（CLI 子命令在 server 不在线时直操作文件）=====

/// 离线清空: 删学习文件 + 清 log 学习行。仅当确认无 server 在线时调用
/// （在线时内存计数会在下次学习时把文件写回来）。
pub fn clear_offline(cfg: &Config) -> usize {
    let n = read_learned(&cfg.learned_path).map(|v| v.len()).unwrap_or(0);
    let _ = fs::remove_file(&cfg.learned_path);
    if let Err(e) = strip_log_learn_lines(&cfg.log_path) {
        eprintln!("清理学习打点失败（{e}）");
    }
    n
}

/// 离线状态: 全部可由文件推导。
pub fn status_offline(cfg: &Config) -> Status {
    Status {
        entries: read_learned(&cfg.learned_path).map(|v| v.len()).unwrap_or(0),
        cap: MAX_COUNT,
        unit: cfg.unit,
        log_bytes: fs::metadata(&cfg.log_path).map(|m| m.len()).unwrap_or(0),
        log_learn_lines: count_learn_lines(&cfg.log_path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A19 二轮踩坑钉子（2026-12-06）：邻接对值序 = (词, 拼音, 次数)——
    /// 首版存反导致个人层候选词/拼音颠倒（实机出 "kuaile"/裸拼音串）；
    /// 且非中文词不成对（A20 英文上屏行不得进联想表）。
    #[test]
    fn assoc_pairs_word_first_and_cjk_only() {
        let mut p = AssocPairs::default();
        let prev = ("shengri".to_string(), "生日".to_string());
        let next = ("kuaile".to_string(), "快乐".to_string());
        p.observe(&prev, &next);
        p.observe(&prev, &next); // count=2 过阈值
        p.observe(&prev, &("xiang".to_string(), "xiang".to_string())); // 裸拼音行
        let items = p.query("shengri", "生日");
        assert_eq!(items.len(), 1, "非中文词不得成对: {items:?}");
        assert_eq!(items[0].0, "快乐", "值序首位=词");
        assert_eq!(items[0].1, "kuaile", "值序次位=拼音");
        assert_eq!(items[0].2, 2);
    }

    /// A19 四轮（2026-12-06）删边 + 黑名单：remove_edge 移除并拦后续
    /// observe/seed 挖回（tombstone 文件 I/O 在 Learner::assoc_remove，
    /// E2E 经 sock 覆盖）。
    #[test]
    fn assoc_pairs_remove_edge_bans_remining() {
        let mut p = AssocPairs::default();
        let prev = ("da".to_string(), "打".to_string());
        let next = ("zuokantianwaiyunjuanyunshu".to_string(), "坐看天外云卷云舒".to_string());
        p.observe(&prev, &next);
        p.observe(&prev, &next); // count=2
        assert!(p.query("da", "打").len() == 1);
        assert!(p.remove_edge(&prev, "坐看天外云卷云舒"), "个人边应删掉");
        assert!(p.query("da", "打").is_empty(), "删后不可再查到");
        // 黑名单拦回：再 observe 同边（重启 seed 复挖场景）不得复活
        p.observe(&prev, &next);
        p.observe(&prev, &next);
        assert!(p.query("da", "打").is_empty(), "黑名单边不得挖回");
        // 非个人边（词库成组词场景）返回 false
        assert!(!p.remove_edge(&prev, "快乐"));
    }

    /// LINGXI_LEARNED_PATH / LINGXI_LOG_PATH 覆盖默认路径（ROADMAP §3.1
    /// 测试隔离）：设了用覆盖值，删了回默认；CLI 离线子命令同享此构造。
    #[test]
    fn config_from_env_path_overrides() {
        let dir = std::env::temp_dir().join(format!("lingxi-learn-env-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let learned = dir.join("e2e-learned.dict.yaml");
        let log = dir.join("e2e-commits.log");

        std::env::set_var("LINGXI_LEARNED_PATH", &learned);
        std::env::set_var("LINGXI_LOG_PATH", &log);
        let cfg = Config::from_env();
        assert_eq!(cfg.learned_path, learned);
        assert_eq!(cfg.log_path, log);

        std::env::remove_var("LINGXI_LEARNED_PATH");
        std::env::remove_var("LINGXI_LOG_PATH");
        let cfg = Config::from_env();
        assert_ne!(cfg.learned_path, learned);
        assert_ne!(cfg.log_path, log);
        assert!(cfg.learned_path.ends_with("learned.dict.yaml"));
        assert!(cfg.log_path.ends_with("commits.log"));

        let _ = fs::remove_dir_all(&dir);
    }

    /// S3.2: from_env 默认路径落 XDG 状态目录（不再依赖仓库 data/）。
    #[test]
    fn default_learned_path_is_xdg_state() {
        std::env::remove_var("LINGXI_LEARNED_PATH");
        let cfg = Config::from_env();
        assert!(cfg.learned_path.ends_with("lingxi/learned.dict.yaml")
            || cfg.learned_path.ends_with("lingxi\\learned.dict.yaml"),
            "默认路径应落 XDG state: {:?}", cfg.learned_path);
    }

    /// §3.3: seed_offline 只读播种——学习条目注入引擎生效，绝不写盘
    /// （diagnose 子命令零副作用；内存衰减口径与 Learner::new 一致但不落文件）。
    /// 外来大写列同走 learn_key 归一（2026-12-09 复核补漏——本测试原夹具
    /// 全小写盖不住播种路径漂移，Learner::new 已归一而 seed_offline 漏改）。
    #[test]
    fn seed_offline_seeds_readonly() {
        // 日期取运行时今天：硬编码日期过 30 天半衰期后本测试自然爆雷
        // （2026-12-06 教训：2026-11-05 夹具 31 天后次数衰减 3→1，
        // 13781+1×unit < 时间 169881，翻盘断言失效）
        let (y, m, d) = civil_from_days(today_days());
        let line = format!(
            "---\n...\n实践\tshi jian\t3\t{y:04}-{m:02}-{d:02}\n时间\tSHI JIAN\t1\t{y:04}-{m:02}-{d:02}\n"
        );
        let cfg = tmp_cfg("seed-offline");
        fs::write(&cfg.learned_path, &line).unwrap();
        let e = eng();
        assert_eq!(seed_offline(&e, &cfg), 2, "大写列归一落键不缺席");
        // 生效: 实践 13781+3×100000=313781 > 时间 169881+1×100000=269881
        //（learned 加成叠词典底分）→ 实践首选翻盘；时间在场即大写列归一
        assert_eq!(e.query("shijian", 5)[0].text, "实践");
        assert!(
            e.query("shijian", 5).iter().any(|c| c.text == "时间"),
            "大写列归一后可匹配"
        );
        // 零副作用: 文件逐字节不变
        assert_eq!(fs::read_to_string(&cfg.learned_path).unwrap(), line);
        // 文件缺失 = 空播种
        let cfg2 = tmp_cfg("seed-offline");
        assert_eq!(seed_offline(&e, &cfg2), 0);
    }

    fn tmp_cfg(tag: &str) -> Config {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lingxi-learn-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
        fs::create_dir_all(&dir).unwrap();
        Config {
            learned_path: dir.join("learned.dict.yaml"),
            log_path: dir.join("commits.log"),
            unit: 100_000.0,
            max_log_bytes: MAX_LOG_BYTES,
            decay_days: DEFAULT_DECAY_DAYS,
        }
    }

    fn eng() -> Arc<Engine> {
        let mut by_first = HashMap::new();
        let mut weight_sum = 0.0;
        for (w, p, wt) in [
            ("时间", "shi jian", 169_881.0f64),
            ("事件", "shi jian", 32_523.0),
            ("实践", "shi jian", 13_781.0),
        ] {
            weight_sum += wt;
            let first = p.split(' ').next().unwrap();
            by_first
                .entry(first)
                .or_insert_with(Vec::new)
                .push(lingxi_core::dict::DictEntry::new(w, p, wt));
        }
        let dict = lingxi_core::dict::Dictionary { by_first, total: 3, weight_sum };
        Arc::new(Engine::from_dict(dict))
    }

    fn first(l: &Learner, input: &str) -> String {
        l.engine.query(input, 5).first().map(|c| c.text.clone()).unwrap_or_default()
    }

    // ---- 过滤规则（规格定死: 非空 / 含 CJK / 完整可切分）----

    #[test]
    fn filters_reject_garbage() {
        let l = Learner::new(eng(), tmp_cfg("filter"));
        assert!(!l.observe("", "实践"), "空 input");
        assert!(!l.observe("shijian", ""), "空 text");
        assert!(!l.observe("shijian", "hello"), "text 无 CJK");
        assert!(!l.observe("zhongg", "中"), "尾部残缺音节");
        assert!(!l.observe("123", "实践"), "input 无字母");
        assert_eq!(l.status().entries, 0);
    }

    // ---- 计数上限（防刷爆）----

    #[test]
    fn count_caps_at_30_and_stops_io() {
        let cfg = tmp_cfg("cap");
        let l = Learner::new(eng(), cfg.clone());
        for _ in 0..100 {
            l.observe("shijian", "实践");
        }
        assert_eq!(l.status().entries, 1, "幂等: 同 (input,text) 只一条");
        let stored = read_learned(&cfg.learned_path).unwrap();
        assert_eq!(
            stored,
            vec![("实践".into(), "shijian".into(), 30, today_days())],
            "封顶 30（第 4 列为最后更新日）"
        );
        assert_eq!(
            first(&l, "shijian"),
            "实践",
            "30×100000+13781 远超 时间169881"
        );
        // 封顶后继续 observe: 不再变化（文件不改写）
        let mtime1 = fs::metadata(&cfg.learned_path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert!(!l.observe("shijian", "实践"), "到顶返回 false");
        let mtime2 = fs::metadata(&cfg.learned_path).unwrap().modified().unwrap();
        assert_eq!(mtime1, mtime2, "到顶后不再写文件");
    }

    // ---- A18 删词/置顶（2026-12-06）----

    /// 删词：学习条目删除热生效（首位回词库序）+ 文件写回；词库词不可删。
    #[test]
    fn learn_remove_deletes_entry_live() {
        let cfg = tmp_cfg("remove");
        let l = Learner::new(eng(), cfg.clone());
        assert!(l.observe("shijian", "实践"));
        assert_eq!(l.status().entries, 1);
        assert!(l.remove("shijian", "实践"), "学习条目应可删");
        assert_eq!(l.status().entries, 0);
        assert!(!l.remove("shijian", "实践"), "重复删 = false");
        assert!(!l.remove("shijian", "时间"), "词库词（无学习条目）= false");
        assert_eq!(first(&l, "shijian"), "时间", "删除后热生效回词库序");
        let stored = read_learned(&cfg.learned_path).unwrap_or_default();
        assert!(stored.is_empty(), "文件写回已空: {stored:?}");
    }

    /// 置顶：learned 满次数热生效（首位翻盘）+ overrides 持久层写入
    /// （env 口径=E2E/测试隔离落点）；同词同音再置顶=替换不重复。
    #[test]
    fn override_boost_pins_and_persists() {
        // env 注入 tmp overrides 路径（进程全局，测试内还原）——boost 写盘
        // 落点跟随 override_write_target() 的 env 口径，天然隔离真实数据目录。
        let old = std::env::var_os("LINGXI_OVERRIDES");
        let dir = std::env::temp_dir().join(format!(
            "lingxi-boost-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().elapsed().unwrap().as_nanos()
        ));
        let ovr = dir.join("overrides.dict.yaml");
        std::env::set_var("LINGXI_OVERRIDES", &ovr);
        let l = Learner::new(eng(), tmp_cfg("boost"));
        assert_eq!(first(&l, "shijian"), "时间");
        assert!(l.boost("shijian", "实践").is_ok());
        assert_eq!(first(&l, "shijian"), "实践", "置顶 learned 满次数热生效");
        let content = fs::read_to_string(&ovr).unwrap();
        assert!(
            content.contains("实践\tshi jian\t2000000"),
            "持久层写入: {content}"
        );
        assert!(!content.contains("时间\t"), "未置顶词不入文件");
        // 同词同音再置顶 = 替换该行，不重复追加
        assert!(l.boost("shijian", "实践").is_ok());
        let content = fs::read_to_string(&ovr).unwrap();
        assert_eq!(content.matches("实践\t").count(), 1, "幂等替换: {content}");
        // 新建文件场景返回 created=true 不再断言（首写已覆盖）。
        // 还原现场
        match old {
            Some(v) => std::env::set_var("LINGXI_OVERRIDES", v),
            None => std::env::remove_var("LINGXI_OVERRIDES"),
        }
        fs::remove_dir_all(&dir).ok();
    }

    // ---- 权重公式端到端（ learner → engine → query ）----

    #[test]
    fn two_commits_flip_ranking_live() {
        let cfg = tmp_cfg("flip");
        let l = Learner::new(eng(), cfg);
        assert_eq!(first(&l, "shijian"), "时间");
        assert!(l.observe("shijian", "实践"));
        assert_eq!(first(&l, "shijian"), "时间", "1 次不翻盘");
        assert!(l.observe("shijian", "实践"));
        assert_eq!(first(&l, "shijian"), "实践", "2 次学习立即生效（无轮询无重启）");
    }

    // ---- 持久化: 原子写 + 播种（重启不丢）----

    #[test]
    fn persist_and_reseed_roundtrip() {
        let cfg = tmp_cfg("seed");
        let l = Learner::new(eng(), cfg.clone());
        l.observe("shijian", "实践");
        l.observe("shijian", "实践"); // ×2: 13781+2×100000 > 169881
        l.observe("zhongguo", "中国"); // 词库没有的词: 纯学习权重 100000
        // 新 learner（模拟重启）从文件播种
        let l2 = Learner::new(eng(), cfg);
        assert_eq!(first(&l2, "shijian"), "实践", "重启后学习成果仍在");
        assert_eq!(first(&l2, "zhongguo"), "中国");
        assert_eq!(l2.status().entries, 2);
    }

    /// 撇号墙学习键经文件往返不失（2026-12-09 复核 P1）：observe("xi'an")
    /// 写盘列存规范键 "xi'an"，重启播种 learn_key 原样还原——旧列空格分
    /// 音节（"xi an"）会被拍平成 "xian"，墙后学习失活（墙挡住连写匹配，
    /// 西安再打不出来）。
    #[test]
    fn apostrophe_wall_survives_reseed() {
        let cfg = tmp_cfg("wall");
        let l = Learner::new(eng(), cfg.clone());
        assert!(l.observe("xi'an", "西安"), "xi'an 应可学习（撇号分段可切分）");
        assert_eq!(
            read_learned(&cfg.learned_path).unwrap(),
            vec![("西安".into(), "xi'an".into(), 1, today_days())],
            "写盘列存规范键，撇号保留（不再写成 xi an）"
        );
        let l2 = Learner::new(eng(), cfg); // 模拟重启播种
        {
            let counts = l2.counts.lock().unwrap();
            assert!(
                counts.contains_key(&("xi'an".into(), "西安".into())),
                "播种键保留撇号墙: {:?}",
                counts.keys().collect::<Vec<_>>()
            );
            assert!(!counts.contains_key(&("xian".into(), "西安".into())), "不得拍平成连写键");
        }
        assert_eq!(first(&l2, "xi'an"), "西安", "重启后墙键学习仍生效（学习 py 列 xi an 与墙对齐）");
        // 再次 observe 走同键累加，不另开新条
        assert!(l2.observe("xi'an", "西安"));
        assert_eq!(l2.status().entries, 1);
    }

    /// 播种落键与 sync/observe 同口径（learn_key 单一来源，2026-12-09 复查
    /// 收尾）：外来列大小写/ü 归一成 canonical 键——旧实现 py.replace(' ',"")
    /// 原样落键，"SHI JIAN" 成死键（永不匹配任何输入，衰减照走白占名额）。
    #[test]
    fn seed_key_normalizes_case_and_umlaut() {
        let cfg = tmp_cfg("seedkey");
        write_dated(
            &cfg.learned_path,
            &[("时间", "SHI JIAN", 3, "2026-12-01"), ("绿", "Lü", 2, "2026-12-01")],
        );
        let l = Learner::new(eng(), cfg);
        {
            let counts = l.counts.lock().unwrap();
            assert!(counts.contains_key(&("shijian".into(), "时间".into())), "大写列归一");
            assert!(counts.contains_key(&("lv".into(), "绿".into())), "ü→v 归一");
            assert!(
                !counts.contains_key(&("SHIJIAN".into(), "时间".into())),
                "不得残留大写键: {:?}",
                counts.keys().collect::<Vec<_>>()
            );
        }
        assert_eq!(first(&l, "shijian"), "时间", "归一键学习热生效");
    }

    /// 学习文件读取失败（非缺失）时拒绝覆盖写（2026-12-09 复核 P2 数据
    /// 丢失路径）：空内存态若照常写盘会把既有学习数据整个盖掉。
    #[test]
    fn read_failure_blocks_overwrite() {
        let cfg = tmp_cfg("broken");
        write_dated(&cfg.learned_path, &[("实践", "shijian", 9, "2026-12-01")]);
        let l = Learner::new(eng(), cfg.clone());
        // 人为制造读取失败态：直接置位内部标志（无便携的「让文件不可读」手法，
        // Windows 下同进程重开仍可读）
        l.read_broken.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(l.observe("zhongguo", "中国"), "内存学习照常生效");
        assert_eq!(first(&l, "zhongguo"), "中国");
        let stored = read_learned(&cfg.learned_path).unwrap();
        assert_eq!(
            stored,
            vec![("实践".into(), "shijian".into(), 9, days_from_civil(2026, 12, 1))],
            "覆盖写被拦截，文件原样"
        );
        // 显式 learn-clear 解锁：之后恢复写盘（counts 含种子条目+新条目）
        assert_eq!(l.clear(), 2);
        assert!(l.observe("zhongguo", "中国"));
        assert!(cfg.learned_path.exists(), "clear 后写盘恢复");
    }

    #[test]
    fn atomic_write_leaves_no_tmp() {
        let cfg = tmp_cfg("atomic");
        let l = Learner::new(eng(), cfg.clone());
        l.observe("shijian", "实践");
        assert!(!cfg.learned_path.with_extension("yaml.tmp").exists(), "tmp 已 rename");
        let content = fs::read_to_string(&cfg.learned_path).unwrap();
        assert!(content.starts_with('#'), "文件头注释在场");
        assert!(content.contains("实践\tshijian\t1"), "写盘列存规范键（2026-12-09 起不再空格分音节）");
    }

    #[test]
    fn reseed_clamps_out_of_range_counts() {
        let cfg = tmp_cfg("clamp");
        fs::write(
            &cfg.learned_path,
            "# 注释行\n---\nname: x\n...\n坏行\t无次数\n实践\tshi jian\t999\n残\tshi jian\t0\n",
        )
        .unwrap();
        let l = Learner::new(eng(), cfg);
        // 非 4 列行（含缺日期的行）整行跳过: 新写入恒为 4 列，不做旧格式容忍
        assert_eq!(
            read_learned(&l.config().learned_path).unwrap(),
            vec![],
            "999 行缺日期列整行跳过，0/坏行同样跳过"
        );
        assert_eq!(first(&l, "shijian"), "时间", "全是坏行 = 空学习状态");
    }

    // ---- P3-B2: 学习时间衰减 ----

    fn write_dated(path: &Path, rows: &[(&str, &str, u32, &str)]) {
        let mut body = String::from(LEARNED_HEADER);
        for (w, p, c, d) in rows {
            body.push_str(&format!("{w}\t{p}\t{c}\t{d}\n"));
        }
        fs::write(path, body).unwrap();
    }

    #[test]
    fn decay_halves_after_each_halflife_period() {
        let cfg = tmp_cfg("decay");
        // 今日 - 60 天 = 两个完整半衰期 → count 8 → 2
        let old = today_days() - 60;
        let (y, m, d) = civil_from_days(old);
        write_dated(
            &cfg.learned_path,
            &[("实践", "shi jian", 8, &format!("{y:04}-{m:02}-{d:02}"))],
        );
        let l = Learner::new(eng(), cfg.clone());
        // 播种即衰减: 8 >> 2 = 2，并原子写回新计数
        assert_eq!(
            read_learned(&cfg.learned_path).unwrap(),
            vec![("实践".into(), "shijian".into(), 2, today_days())],
            "60 天 = 2 个 30 天周期 → 8 减半两次 = 2；写回列存规范键"
        );
        assert_eq!(first(&l, "shijian"), "实践", "count=2 恰为 M4 翻盘阈值: 13781+2×100000 > 169881");
    }

    #[test]
    fn decay_drops_entries_when_count_reaches_zero() {
        let cfg = tmp_cfg("decay0");
        let old = today_days() - 30 * 8; // 8 个周期: count 30 → 0
        let (y, m, d) = civil_from_days(old);
        write_dated(
            &cfg.learned_path,
            &[("实践", "shi jian", 30, &format!("{y:04}-{m:02}-{d:02}"))],
        );
        let l = Learner::new(eng(), cfg.clone());
        assert_eq!(l.status().entries, 0, "衰减到 0 的条目删除");
        assert!(!cfg.learned_path.exists() || read_learned(&cfg.learned_path).unwrap().is_empty(),
            "空学习状态不写文件（或写空表）");
        assert_eq!(first(&l, "shijian"), "时间", "衰减清零后还原词库排名");
    }

    #[test]
    fn decay_leaves_recent_entries_untouched() {
        let cfg = tmp_cfg("decaykeep");
        let recent = today_days() - 29; // 不足一个半衰期
        let (y, m, d) = civil_from_days(recent);
        write_dated(
            &cfg.learned_path,
            &[("实践", "shi jian", 10, &format!("{y:04}-{m:02}-{d:02}"))],
        );
        let l = Learner::new(eng(), cfg.clone());
        assert_eq!(
            read_learned(&cfg.learned_path).unwrap(),
            vec![("实践".into(), "shi jian".into(), 10, recent)],
            "29 天 < 30 天半衰期: 不衰减、不写回"
        );
        assert_eq!(first(&l, "shijian"), "实践", "近期学习不受影响");
    }

    /// 写盘不动未变动条目的最后更新日（2026-11-24 修复：此前全文件盖当天，
    /// 重启播种即全量重置衰减计时）。场景：旧条目 25 天（未到半衰期），期间
    /// 选了别的词触发写盘 → 旧条目日期必须原样。
    #[test]
    fn write_keeps_untouched_entries_dates() {
        let cfg = tmp_cfg("dates");
        let old = today_days() - 25;
        let (y, m, d) = civil_from_days(old);
        write_dated(
            &cfg.learned_path,
            &[("实践", "shi jian", 4, &format!("{y:04}-{m:02}-{d:02}"))],
        );
        let l = Learner::new(eng(), cfg.clone());
        assert!(l.observe("zhongguo", "中国"));
        let mut stored = read_learned(&cfg.learned_path).unwrap();
        stored.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            stored,
            vec![
                ("中国".into(), "zhongguo".into(), 1, today_days()),
                ("实践".into(), "shijian".into(), 4, old),
            ],
            "新选的词记今天，没动的旧条目保留自己的最后更新日；列存规范键"
        );
    }

    /// 重启播种按各条目自己的日期衰减：35 天没再选的条目在重启时衰减，期间
    /// 写盘的其他条目不受影响（修复前它的日期会被盖成今天 → 永不衰减）。
    #[test]
    fn reseed_decays_by_each_entrys_own_date() {
        let cfg = tmp_cfg("reseed-date");
        let l = Learner::new(eng(), cfg.clone());
        {
            // 手造「35 天没再选」的内存态（拨不了时钟，同 decay_tick 测试手法）
            let mut counts = l.counts.lock().unwrap();
            counts.insert(("shijian".into(), "实践".into()), (4, today_days() - 35));
        }
        assert!(l.observe("zhongguo", "中国"));
        let l2 = Learner::new(eng(), cfg.clone()); // 模拟重启
        let mut stored = read_learned(&cfg.learned_path).unwrap();
        stored.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            stored,
            vec![
                ("中国".into(), "zhongguo".into(), 1, today_days()),
                ("实践".into(), "shijian".into(), 2, today_days()),
            ],
            "35 天 ≥ 一个半衰期：4 → 2；今天刚选的词不动"
        );
        assert_eq!(first(&l2, "shijian"), "实践", "count=2 仍在 M4 翻盘阈值上");
    }

    #[test]
    fn decay_tick_and_disable_and_old_format() {
        // decay_tick: 手造过期计数表（内存态）→ tick 后衰减写回
        let cfg = tmp_cfg("tick");
        let l = Learner::new(eng(), cfg.clone());
        {
            let mut counts = l.counts.lock().unwrap();
            counts.insert(
                ("shijian".into(), "实践".into()),
                (16, today_days() - 30), // 1 个周期 → 8
            );
        }
        l.decay_tick();
        assert_eq!(
            read_learned(&cfg.learned_path).unwrap(),
            vec![("实践".into(), "shijian".into(), 8, today_days())],
            "tick 衰减 16→8 并写回"
        );
        // 立即再 tick: 无新周期，不写回
        let mtime = fs::metadata(&cfg.learned_path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        l.decay_tick();
        assert_eq!(
            fs::metadata(&cfg.learned_path).unwrap().modified().unwrap(),
            mtime,
            "无新周期不写回"
        );

        // LINGXI_DECAY_HALFLIFE_DAYS=0 关闭衰减
        let cfg2 = tmp_cfg("nodecay");
        let mut c2 = cfg2.clone();
        c2.decay_days = 0;
        let old = today_days() - 300;
        let (y, m, d) = civil_from_days(old);
        write_dated(
            &cfg2.learned_path,
            &[("实践", "shi jian", 10, &format!("{y:04}-{m:02}-{d:02}"))],
        );
        let l2 = Learner::new(eng(), c2);
        assert_eq!(first(&l2, "shijian"), "实践", "关闭衰减: 300 天前条目仍按 10 次生效");

        // 非 4 列/坏日期行: 整行跳过（不学习、不误解释）
        let cfg3 = tmp_cfg("oldfmt");
        fs::write(
            &cfg3.learned_path,
            "# h\n---\n...\n实践\tshi jian\t6\t2026-13-99\n",
        )
        .unwrap();
        let l3 = Learner::new(eng(), cfg3);
        assert_eq!(first(&l3, "shijian"), "时间", "坏日期行整行跳过，不学习");
    }

    #[test]
    fn civil_days_roundtrip() {
        // Hinnant 换算往返 + 已知锚点（2026-11-01 = M4 收官日）
        let today = today_days();
        let (y, m, d) = civil_from_days(today);
        assert_eq!(days_from_civil(y, m, d), today);
        let anchor = days_from_civil(2026, 11, 1);
        let (y2, m2, d2) = civil_from_days(anchor);
        assert_eq!((y2, m2, d2), (2026, 11, 1));
        assert_eq!(days_from_civil(1970, 1, 1), 0, "epoch 锚点");
    }

    // ---- commits.log: 三列/两列解析 + 轮转 ----

    #[test]
    fn log_line_parsing_three_and_two_col() {
        assert_eq!(
            parse_log_line("1793476379\tshijian\t实践"),
            Some(LogLine { input: Some("shijian".into()), text: "实践".into() })
        );
        assert_eq!(
            parse_log_line("1793476379\t我打算明天去公园逛逛"),
            Some(LogLine { input: None, text: "我打算明天去公园逛逛".into() }),
            "两列行 = 无 input 上屏（如续写）"
        );
        assert_eq!(parse_log_line(""), None);
        assert_eq!(parse_log_line("只有一列"), None);
        assert_eq!(parse_log_line("1\t\t实践"), None, "空 input 不算三列");
    }

    #[test]
    fn log_commit_writes_normalized_three_col() {
        let cfg = tmp_cfg("log3");
        log_commit(&cfg, Some("Shi'Jian"), "实践");
        log_commit(&cfg, None, "续写");
        let content = fs::read_to_string(&cfg.log_path).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(parse_log_line(lines[0]).unwrap().input.as_deref(), Some("shijian"),
                   "input 规范化（大写/撇号剔除）");
        assert_eq!(parse_log_line(lines[1]).unwrap().input, None);
    }

    #[test]
    fn log_rotates_past_threshold() {
        let cfg = tmp_cfg("rotate");
        let mut cfg = cfg.clone();
        cfg.max_log_bytes = 200;
        for i in 0..20 {
            log_commit(&cfg, Some("shijian"), &format!("实践{i:0>10}"));
        }
        assert!(cfg.log_path.exists());
        let old = cfg.log_path.with_extension("log.old");
        assert!(old.exists(), "超限后 rename 出 .old");
        assert!(
            fs::metadata(&cfg.log_path).unwrap().len() <= 400,
            "新 log 从轮转点重新积累"
        );
    }

    // ---- learn-clear（在线 + 离线一致）----

    #[test]
    fn clear_restores_dict_ranking_everywhere() {
        let cfg = tmp_cfg("clear");
        let l = Learner::new(eng(), cfg.clone());
        l.observe("shijian", "实践");
        l.observe("shijian", "实践");
        assert_eq!(first(&l, "shijian"), "实践");
        assert_eq!(count_learn_lines(&cfg.log_path), 0, "还没写 log");
        log_commit(&cfg, Some("shijian"), "实践");
        log_commit(&cfg, None, "续写行");
        let n = l.clear();
        assert_eq!(n, 1, "清掉 1 条");
        assert_eq!(first(&l, "shijian"), "时间", "内存+引擎即时还原");
        assert!(!cfg.learned_path.exists(), "学习文件删除");
        let content = fs::read_to_string(&cfg.log_path).unwrap();
        assert!(!content.contains("shijian"), "学习打点行删除");
        assert!(content.contains("续写行"), "两列行保留（审计）");
        // 离线路径等效
        assert_eq!(clear_offline(&cfg), 0, "已空");
        assert_eq!(status_offline(&cfg).entries, 0);
        assert_eq!(status_offline(&cfg).log_learn_lines, 0);
    }
}
