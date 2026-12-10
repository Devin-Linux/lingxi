//! 本地逐键级 LLM 通道（A9，FEATURES §4）：候选异步重排。
//!
//! 服务对象是常驻本机的轻量模型（llama.cpp :8080，Qwen3-1.7B-Q4_0，2026-11-22
//! 基准实证：重排 JSON 协议 130-210ms 质量 5/6、个性化 2/2，见
//! npu-local-llm-task.md §7-11）。逐键级（重排）只走本地——云端 RTT 进不了
//! <250ms 延迟档（任务书 §2 延迟预算）；句级链路（云端兜底）只剩语音整理
//! 在用（voice.rs，Linux 现役）。
//!
//! 历史注记：A9 同轮带过句尾联想（assoc op + 前端停顿出词），2026-11-22
//! 主人实机判定鸡肋当日撤除（前后端通道全删，零冗余纪律）。
//!
//! 硬性约束落位：
//! 1. 按键路径零影响——on_query_rerank 只做条件判定/缓存查找/入队（锁内
//!    微秒级），LLM 调用全部在独立工作线程。
//! 2. AI 不合成词条——重排结果只能是词库候选中的既有文本，落位动作在
//!    protocol.rs（提升到第 2 位、comment="AI↑"）：第 1 位/空格永不参与
//!    （原 S1 同款不变量，protocol.rs "重排不动第 1 位"），数字键仍纯词库。
//! 3. 降级无感——端点不在/超时/垃圾输出全部静默（仅熔断开启时打一行日志），
//!    3 连败 30s 熔断；llama.cpp 未启动 = 连接秒拒 = 快速进熔断，通道零存在感。
//! 4. 零新依赖——HTTP 手写（crate::http），本地 http 无 key 走 TcpStream
//!    明文路径，不经 curl 子进程。
//!
//! 工作线程模型：单线程 + "最新任务槽"（latest wins）。**无 200ms 去抖**：
//! 重排要跟上每次击键（旧结果被槽逐出即弃），去抖反而把 250ms 预算吃掉。
//!
//! 配置：local-llm.conf（config_dir()/lingxi/，LINGXI_LOCAL_LLM_CHAIN 覆盖），
//! 与 cloud-llm.conf 同节式格式、取第一节；文件缺失/无有效平台 → 缺省
//! env 端点（http://127.0.0.1:8080）。每次调用现读，保存即生效（热生效纪律）。
//! LINGXI_LOCAL_AI=0 整体关闭。

use crate::http;
use lingxi_core::engine::{normalize, strip_apostrophes};
use lingxi_core::syllables;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// 异步通道三态（原 enhance.rs 的 Status，随 2026-11-28 续写撤除迁入）：
/// protocol.rs 据此序列化 rerank 字段（off|pending|ready）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// 不满足触发条件 / 熔断中 / LLM 关闭 / 该输入已判负
    Off,
    /// 已触发旁路请求，尚无结果（前端据此安排空闲重查）
    Pending,
    /// 缓存有结果（已随 query 响应下发）
    Ready,
}

/// 无依赖 64 位 FNV-1a：缓存键的上文哈希（非密码学，防碰撞混淆即可）。
/// （原 enhance.rs 定义，随 2026-11-28 续写撤除迁入。）
fn fnv1a64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// 缓存上限，超限整体清空（"简单粗暴即可"）。
const CACHE_CAP: usize = 512;

/// 连续失败多少次后熔断。
const BREAKER_FAILS: u32 = 3;

/// 重排打分的候选窗口（bench 2026-11-22 口径：top-5，JSON 协议）。
const RERANK_TOP_N: usize = 5;

#[derive(Clone, Debug)]
pub struct Config {
    /// local-llm.conf 路径（LINGXI_LOCAL_LLM_CHAIN 覆盖；缺省 config_dir
    /// /lingxi/local-llm.conf，与 cloud-llm.conf 同目录族）。文件缺失/无
    /// 有效平台 → 单 env 端点。
    pub chain_path: PathBuf,
    /// 缺省端点基址（LINGXI_LOCAL_LLM_URL；路径缺省拼 /v1/chat/completions，
    /// 显式路径按 http.rs 语义作为完整请求路径覆盖）
    pub url: String,
    /// 模型名（LINGXI_LOCAL_LLM_MODEL；本地 llama-server 留空 = 不带 model）
    pub model: String,
    /// 鉴权 key（LINGXI_LOCAL_LLM_API_KEY；本地部署留空）
    pub api_key: String,
    /// 重排整轮超时（LINGXI_LOCAL_RERANK_TIMEOUT_MS，默认 250ms——bench
    /// 实测 130-210ms，超时即放弃该次重排，不判负可重试）
    pub rerank_timeout: Duration,
    /// 触发重排的最小候选数（LINGXI_LOCAL_RERANK_MIN_CANDS，默认 3；
    /// 候选太少无重排价值）
    pub min_candidates: usize,
    /// 触发重排的最小音节数（LINGXI_LOCAL_RERANK_MIN_SYL，默认 2——
    /// yisi 两音节个性化案例必须通过）
    pub min_syllables: usize,
    /// LINGXI_LOCAL_AI=0 整体关闭
    pub disabled: bool,
    /// 熔断时长（默认 30s；测试可调小，不走环境变量）
    pub breaker_open: Duration,
    /// 连续失败多少次熔断（默认 3；测试可调大以隔离熔断）
    pub breaker_fails: u32,
}

impl Config {
    pub fn from_env() -> Config {
        Config {
            chain_path: std::env::var_os("LINGXI_LOCAL_LLM_CHAIN")
                .map(PathBuf::from)
                .unwrap_or_else(|| crate::paths::config_dir().join("lingxi").join("local-llm.conf")),
            url: std::env::var("LINGXI_LOCAL_LLM_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:8080".to_string()),
            model: std::env::var("LINGXI_LOCAL_LLM_MODEL").unwrap_or_default(),
            api_key: std::env::var("LINGXI_LOCAL_LLM_API_KEY").unwrap_or_default(),
            rerank_timeout: Duration::from_millis(env_u64("LINGXI_LOCAL_RERANK_TIMEOUT_MS", 250)),
            min_candidates: env_u64("LINGXI_LOCAL_RERANK_MIN_CANDS", 3) as usize,
            min_syllables: env_u64("LINGXI_LOCAL_RERANK_MIN_SYL", 2) as usize,
            disabled: std::env::var("LINGXI_LOCAL_AI").is_ok_and(|v| v == "0"),
            breaker_open: Duration::from_secs(30),
            breaker_fails: BREAKER_FAILS,
        }
    }

    /// 测试/协议便捷构造：整体关闭（不 spawn 工作线程，零开销）。
    pub fn disabled() -> Config {
        let mut c = Config::from_env();
        c.disabled = true;
        c
    }
}

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// 失败定性：传输类瞬态可重试；垃圾类确定性不重试（判负）。
#[derive(PartialEq, Eq, Clone, Copy)]
enum CallFail {
    Transport,
    Garbage,
}

/// 重排任务（缓存键 → 模型返回选中词的**文本**而非序号：候选列表随学习
/// 演化，文本匹配天然抗漂移；命中时找不到同文本则优雅跳过）。
struct RerankJob {
    key: String,
    spaced: String,
    context: String,
    /// 送排的候选词文本（引擎序，≤ top-5）
    candidates: Vec<String>,
}

/// A22 联想筛选任务（2026-12-06）：从 assoc_next 合并池（≤8 词库/个人候选）
/// 里按会话上文挑 3 个。**只挑不生成**（A9 同款纪律：输出必须 ⊆ 候选），
/// 词库出词、模型只排序——生成式不进按键路径的红线不破。
struct AssocJob {
    key: String,
    /// 刚上屏的词（prompt 的「刚输入」段）
    prev_text: String,
    context: String,
    /// 合并池候选词文本（数据序，≤ 8）
    candidates: Vec<String>,
}

/// 工作槽任务二态：逐键重排 / 联想筛选（同一 worker 线程串行消化，
/// latest-wins 顶槽语义共用）。
enum Job {
    Rerank(RerankJob),
    Assoc(AssocJob),
}

struct State {
    /// 重排缓存: 键 → Some(选中词文本) / None 判负（同输入不再打模型）
    rerank_cache: HashMap<String, Option<String>>,
    rerank_inflight: HashSet<String>,
    /// A22 联想筛选缓存: 键 → Some(有序词表) / None 判负
    assoc_cache: HashMap<String, Option<Vec<String>>>,
    assoc_inflight: HashSet<String>,
    /// 连续失败计数（成功清零）
    fails: u32,
    /// 熔断截止时刻（Some 期间只出一行日志、只给 Off）
    open_until: Option<Instant>,
}

impl State {
    /// 是否允许发起调用。熔断到期自动收拢（单工作线程天然保证半开期最多
    /// 一个试探请求，无需显式 HalfOpen 态）。
    fn allow(&mut self) -> bool {
        match self.open_until {
            None => true,
            Some(until) if Instant::now() >= until => {
                self.open_until = None;
                true
            }
            Some(_) => false,
        }
    }

    fn insert_rerank(&mut self, key: String, pick: Option<String>) {
        if self.rerank_cache.len() >= CACHE_CAP {
            self.rerank_cache.clear();
        }
        self.rerank_cache.insert(key, pick);
    }

    fn insert_assoc(&mut self, key: String, order: Option<Vec<String>>) {
        if self.assoc_cache.len() >= CACHE_CAP {
            self.assoc_cache.clear();
        }
        self.assoc_cache.insert(key, order);
    }
}

struct Slot {
    /// 最新任务槽：新任务顶掉旧任务（旧任务解除在途，不缓存不计失败）
    job: Option<Job>,
    stop: bool,
}

struct Shared {
    cfg: Config,
    state: Mutex<State>,
    slot: Mutex<Slot>,
    cv: Condvar,
}

/// 本地逐键级通道句柄。disabled 构造时不 spawn 工作线程（协议测试零开销）。
pub struct LocalLlm {
    shared: Arc<Shared>,
    _worker: Option<JoinHandle<()>>,
}

impl Drop for LocalLlm {
    fn drop(&mut self) {
        {
            let mut slot = self.shared.slot.lock().unwrap();
            slot.stop = true;
        }
        self.shared.cv.notify_all();
    }
}

impl LocalLlm {
    pub fn new(cfg: Config) -> LocalLlm {
        let shared = Arc::new(Shared {
            cfg,
            state: Mutex::new(State {
                rerank_cache: HashMap::new(),
                rerank_inflight: HashSet::new(),
                assoc_cache: HashMap::new(),
                assoc_inflight: HashSet::new(),
                fails: 0,
                open_until: None,
            }),
            slot: Mutex::new(Slot { job: None, stop: false }),
            cv: Condvar::new(),
        });
        let worker = if shared.cfg.disabled {
            None
        } else {
            let s = Arc::clone(&shared);
            Some(std::thread::Builder::new()
                .name("local-llm".into())
                .spawn(move || worker_loop(s))
                .expect("spawn local-llm worker"))
        };
        LocalLlm { shared, _worker: worker }
    }

    /// 候选异步重排（query 臂调用，锁内只判定/查缓存/入队）。
    /// 返回 (状态, 选中词文本)：Ready 且有词时由 protocol.rs 提升到第 2 位。
    pub fn on_query_rerank(
        &self,
        flat_input: &str,
        context: &str,
        cand_texts: &[&str],
    ) -> (Status, Option<String>) {
        let cfg = &self.shared.cfg;
        if cfg.disabled || cand_texts.len() < cfg.min_candidates {
            return (Status::Off, None);
        }
        // 缓存键剥撇号（R9/#9 同口径）；上下文进键——个性化重排的价值就在
        // 同拼音不同上文给不同答案（yisi 案例）
        let norm = strip_apostrophes(&normalize(flat_input));
        let Some(syls) = syllables::segment(&norm) else {
            return (Status::Off, None);
        };
        if syls.len() < cfg.min_syllables {
            return (Status::Off, None);
        }
        let context = context.trim();
        let key = if context.is_empty() {
            format!("r:{norm}")
        } else {
            format!("r:{norm}#{:016x}", fnv1a64(context))
        };

        let mut st = self.shared.state.lock().unwrap();
        // 熔断中直接 off（含缓存也不给——降级与纯词库行为完全一致）
        if !st.allow() {
            return (Status::Off, None);
        }
        if let Some(pick) = st.rerank_cache.get(&key) {
            return match pick {
                Some(text) => (Status::Ready, Some(text.clone())),
                None => (Status::Off, None), // 判负
            };
        }
        if st.rerank_inflight.contains(&key) {
            return (Status::Pending, None);
        }
        st.rerank_inflight.insert(key.clone());
        drop(st);

        let job = RerankJob {
            key,
            spaced: syls.join(" "),
            context: context.to_string(),
            candidates: cand_texts.iter().take(RERANK_TOP_N).map(|s| (*s).to_string()).collect(),
        };
        self.enqueue(Job::Rerank(job));
        (Status::Pending, None)
    }

    /// A22 联想筛选（2026-12-06）：assoc_next 合并池（≤8）按上文挑 3。
    /// 缓存键含上文哈希（同词不同上下文给不同序——本功能价值点）；判负
    /// 缓存 None。返回 (状态, 有序词表)：Ready 由 protocol 按序重排池。
    pub fn on_assoc_filter(
        &self,
        prev_py_joined: &str,
        prev_text: &str,
        context: &str,
        candidates: &[&str],
    ) -> (Status, Option<Vec<String>>) {
        let cfg = &self.shared.cfg;
        if cfg.disabled || candidates.len() < 3 {
            return (Status::Off, None); // 候选不足 3 条无筛选价值
        }
        let context = context.trim();
        let key = format!("a:{prev_py_joined}#{prev_text}#{:016x}", fnv1a64(context));
        let mut st = self.shared.state.lock().unwrap();
        if !st.allow() {
            return (Status::Off, None);
        }
        if let Some(order) = st.assoc_cache.get(&key) {
            return match order {
                Some(v) => (Status::Ready, Some(v.clone())),
                None => (Status::Off, None), // 判负
            };
        }
        if st.assoc_inflight.contains(&key) {
            return (Status::Pending, None);
        }
        st.assoc_inflight.insert(key.clone());
        drop(st);
        let job = AssocJob {
            key,
            prev_text: prev_text.to_string(),
            context: context.to_string(),
            candidates: candidates.iter().take(8).map(|s| (*s).to_string()).collect(),
        };
        self.enqueue(Job::Assoc(job));
        (Status::Pending, None)
    }

    /// 入队（latest-wins：新任务顶掉旧任务，旧任务解除在途标记）。
    fn enqueue(&self, job: Job) {
        let evicted = {
            let mut slot = self.shared.slot.lock().unwrap();
            slot.job.replace(job).map(|old| match old {
                Job::Rerank(j) => j.key,
                Job::Assoc(j) => j.key,
            })
        };
        if let Some(key) = evicted {
            let mut st = self.shared.state.lock().unwrap();
            st.rerank_inflight.remove(&key);
            st.assoc_inflight.remove(&key);
        }
        self.shared.cv.notify_one();
    }
}

fn worker_loop(shared: Arc<Shared>) {
    loop {
        let job = {
            let mut slot = shared.slot.lock().unwrap();
            while slot.job.is_none() && !slot.stop {
                slot = shared.cv.wait(slot).unwrap();
            }
            if slot.stop {
                return;
            }
            slot.job.take()
        };
        let Some(job) = job else { continue };
        match job {
            Job::Rerank(j) => {
                let res = rerank_call(&shared.cfg, &j);
                let mut st = shared.state.lock().unwrap();
                st.rerank_inflight.remove(&j.key);
                match res {
                    Ok(pick) => {
                        record_success(&mut st);
                        st.insert_rerank(j.key, pick);
                    }
                    Err(CallFail::Garbage) => {
                        record_success(&mut st);
                        st.insert_rerank(j.key, None);
                    }
                    Err(CallFail::Transport) => record_transport_fail(&shared.cfg, &mut st),
                }
            }
            Job::Assoc(j) => {
                let res = assoc_call(&shared.cfg, &j);
                let mut st = shared.state.lock().unwrap();
                st.assoc_inflight.remove(&j.key);
                match res {
                    Ok(order) => {
                        record_success(&mut st);
                        st.insert_assoc(j.key, order);
                    }
                    // assoc_call 垃圾输出以 Ok(None) 表达（判负缓存），
                    // 此臂类型上可达、实践不可达——同样按判负处理保 exhaustiveness
                    Err(CallFail::Garbage) => {
                        record_success(&mut st);
                        st.insert_assoc(j.key, None);
                    }
                    Err(CallFail::Transport) => record_transport_fail(&shared.cfg, &mut st),
                }
            }
        }
    }
}

/// 成功/垃圾（判负）路径：清零熔断计数。
fn record_success(st: &mut State) {
    st.fails = 0;
    st.open_until = None;
}

/// 传输失败路径：计满开熔断（一行日志）。
fn record_transport_fail(cfg: &Config, st: &mut State) {
    st.fails += 1;
    if st.fails >= cfg.breaker_fails && st.open_until.is_none() {
        st.open_until = Some(Instant::now() + cfg.breaker_open);
        eprintln!(
            "lingxi-server: 本地逐键级通道连续 {} 次传输失败，熔断 {}ms（{} 未启动？）",
            st.fails,
            cfg.breaker_open.as_millis(),
            cfg.url
        );
    }
}

/// 现读 local-llm.conf 取第一节；缺失/无有效平台 → 缺省 env 端点。
/// （每次调用现读：改端点/换模型保存即生效，与 cloud-llm.conf 同纪律。）
fn current_platform(cfg: &Config) -> crate::llm_chain::Platform {
    crate::llm_chain::load_file(&cfg.chain_path)
        .and_then(|v| v.into_iter().next())
        .unwrap_or(crate::llm_chain::Platform {
            name: String::new(),
            url: cfg.url.clone(),
            model: cfg.model.clone(),
            api_key: cfg.api_key.clone(),
            timeout: None,
            extra: None,
        })
}

/// 重排一次调用：HTTP → 解析 → {"best": 序号} 校验。Ok(Some(text)) = 选中
/// 词库既有文本；Ok(None) = 垃圾输出（判负）；Err = 传输失败。
fn rerank_call(cfg: &Config, job: &RerankJob) -> Result<Option<String>, CallFail> {
    let p = current_platform(cfg);
    let ep = http::parse_endpoint(&p.url).map_err(|_| CallFail::Transport)?;
    let mut body = serde_json::json!({
        "messages": [{"role": "user", "content": rerank_prompt(&job.spaced, &job.context, &job.candidates)}],
        "temperature": 0,
        "max_tokens": 12,
        // Qwen3 系思考块先吃光 max_tokens 再毁 JSON 解析——per-request 钉死
        // 关闭（本机 Qwen3-1.7B 实测有效）
        "chat_template_kwargs": {"enable_thinking": false},
    });
    if !p.model.is_empty() {
        body["model"] = serde_json::Value::String(p.model.clone());
    }
    crate::llm_chain::merge_extra(&mut body, &p);
    let key = (!p.api_key.is_empty()).then_some(p.api_key.as_str());
    let resp = http::post_json_auth(
        &ep,
        "/v1/chat/completions",
        &body.to_string(),
        key,
        p.timeout.unwrap_or(cfg.rerank_timeout),
    )
    .map_err(|_| CallFail::Transport)?;
    let v: serde_json::Value = serde_json::from_str(&resp).map_err(|_| CallFail::Transport)?;
    let content = v["choices"][0]["message"]["content"].as_str().ok_or(CallFail::Transport)?;
    match parse_best(content, job.candidates.len()) {
        Some(idx) => Ok(Some(job.candidates[idx - 1].clone())),
        None => Err(CallFail::Garbage),
    }
}

/// 从模型输出提取 {"best": N}：容忍包裹文字/空白，N ∈ 1..=n 才有效。
fn parse_best(content: &str, n: usize) -> Option<usize> {
    let t = content.trim();
    let start = t.find('{')?;
    let end = t[start..].find('}')? + start;
    let v: serde_json::Value = serde_json::from_str(&t[start..=end]).ok()?;
    let b = v.get("best")?.as_i64()?;
    if b >= 1 && (b as usize) <= n {
        Some(b as usize)
    } else {
        None
    }
}

/// A22 联想筛选一次调用：HTTP → 解析 JSON 词表 → 校验 ⊆ 候选（只挑不
/// 生成）。Ok(Some(有序词表)) = 有效筛选；Ok(None) = 垃圾输出（判负）。
fn assoc_call(cfg: &Config, job: &AssocJob) -> Result<Option<Vec<String>>, CallFail> {
    let p = current_platform(cfg);
    let ep = http::parse_endpoint(&p.url).map_err(|_| CallFail::Transport)?;
    let mut body = serde_json::json!({
        "messages": [{"role": "user", "content": assoc_prompt(&job.prev_text, &job.context, &job.candidates)}],
        "temperature": 0,
        "max_tokens": 48,
        // Qwen3 系思考块先吃光 max_tokens 再毁 JSON 解析——per-request 钉死关闭
        "chat_template_kwargs": {"enable_thinking": false},
    });
    if !p.model.is_empty() {
        body["model"] = serde_json::Value::String(p.model.clone());
    }
    crate::llm_chain::merge_extra(&mut body, &p);
    let key = (!p.api_key.is_empty()).then_some(p.api_key.as_str());
    let resp = http::post_json_auth(
        &ep,
        "/v1/chat/completions",
        &body.to_string(),
        key,
        p.timeout.unwrap_or(cfg.rerank_timeout),
    )
    .map_err(|_| CallFail::Transport)?;
    let v: serde_json::Value = serde_json::from_str(&resp).map_err(|_| CallFail::Transport)?;
    let content = v["choices"][0]["message"]["content"].as_str().ok_or(CallFail::Transport)?;
    Ok(parse_assoc_order(content, &job.candidates))
}

/// 从模型输出提取 JSON 字符串数组，逐词校验 ∈ 候选（保持模型序、去重）；
/// 有效词 <2 判负返回 None。
fn parse_assoc_order(content: &str, candidates: &[String]) -> Option<Vec<String>> {
    let t = content.trim();
    let Some(start) = t.find('[') else { return None };
    let Some(end) = t[start..].find(']') else { return None };
    let Ok(v) = serde_json::from_str::<Vec<String>>(&t[start..=start + end]) else {
        return None;
    };
    let mut out: Vec<String> = Vec::new();
    for w in v {
        if candidates.iter().any(|c| c == &w) && !out.iter().any(|x| x == &w) {
            out.push(w);
        }
    }
    (out.len() >= 2).then_some(out)
}

fn assoc_prompt(prev_text: &str, context: &str, candidates: &[String]) -> String {
    let mut s = String::from(
        "你是输入法的词语联想筛选器。用户刚输入了一个词，请从候选列表中选出         与上文衔接最自然的3个词：只能从候选里选、保持原词不改动，按衔接程度         从高到低排列，只输出 JSON 字符串数组（例如 [\"词\",\"词\",\"词\"]），         不要输出其他内容。\n",
    );
    if !context.is_empty() {
        s.push_str(&format!("上下文：{context}\n"));
    }
    s.push_str(&format!("刚输入的词：{prev_text}\n候选：\n"));
    for (i, c) in candidates.iter().enumerate() {
        s.push_str(&format!("{}. {c}\n", i + 1));
    }
    s.push_str("最衔接的3个词是：");
    s
}

fn rerank_prompt(spaced: &str, context: &str, candidates: &[String]) -> String {
    let mut s = String::from(
        "你是输入法候选重排器。根据上下文语义连贯性，从候选词中选出最合适的一个，\
         只输出 JSON：{\"best\": 序号}，不要输出其他内容。\n",
    );
    if !context.is_empty() {
        s.push_str(&format!("上下文：{context}\n"));
    }
    s.push_str(&format!("输入拼音：{spaced}\n候选：\n"));
    for (i, c) in candidates.iter().enumerate() {
        s.push_str(&format!("{}. {c}\n", i + 1));
    }
    s.push_str("最合适候选的序号是：");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 假 llama-server：按序应答 responses
    /// （耗尽后重复最后一个），请求计数暴露多余调用。
    fn fake_llm(responses: Vec<String>) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let cnt = count.clone();
        std::thread::spawn(move || {
            let mut i = 0usize;
            loop {
                let Ok((mut s, _)) = listener.accept() else { return };
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                loop {
                    let n = s.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                cnt.fetch_add(1, Ordering::SeqCst);
                let body = responses.get(i).cloned().unwrap_or_else(|| {
                    responses.last().cloned().unwrap_or_default()
                });
                i = (i + 1).min(responses.len().saturating_sub(1));
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });
        (format!("http://{addr}"), count)
    }

    fn chat(content: &str) -> String {
        // 用 serde_json 构造：content 常含引号（如 {"best": 2}），手拼必炸
        serde_json::json!({"choices": [{"message": {"content": content}}]}).to_string()
    }

    fn live_cfg(url: &str) -> Config {
        Config {
            chain_path: std::env::temp_dir().join(format!(
                "lingxi-no-local-chain-{}",
                std::process::id()
            )),
            url: url.to_string(),
            model: String::new(),
            api_key: String::new(),
            rerank_timeout: Duration::from_millis(2000),
            min_candidates: 3,
            min_syllables: 2,
            disabled: false,
            breaker_open: Duration::from_millis(150),
            breaker_fails: 3,
        }
    }

    fn cands<'a>(v: &[&'a str]) -> Vec<&'a str> {
        v.to_vec()
    }

    #[test]
    fn parse_best_variants() {
        assert_eq!(parse_best(r#"{"best": 2}"#, 5), Some(2));
        assert_eq!(parse_best("前置文字 {\"best\": 3} 尾巴", 5), Some(3));
        assert_eq!(parse_best(r#"{"best": 6}"#, 5), None, "越界序号无效");
        assert_eq!(parse_best(r#"{"best": 0}"#, 5), None);
        assert_eq!(parse_best("不是 JSON", 5), None);
        assert_eq!(parse_best(r#"{"best": "2"}"#, 5), None, "字符串序号无效");
    }

    #[test]
    fn rerank_end_to_end_pick_and_cache() {
        let (url, _count) = fake_llm(vec![chat(r#"{"best": 3}"#)]);
        let local = LocalLlm::new(live_cfg(&url));
        // yisi = yi+si 两音节；候选 ≥3
        let (st, pick) = local.on_query_rerank("yisi", "她脸上露出一丝微笑",
            &cands(&["意思", "一四", "一丝", "疑似"]));
        assert_eq!(st, Status::Pending, "首查应入队: {st:?}");
        assert_eq!(pick, None);
        // 等工作线程完成（timeout 2s 远大于本地 fake 往返）
        for _ in 0..100 {
            let (st, pick) = local.on_query_rerank("yisi", "她脸上露出一丝微笑",
                &cands(&["意思", "一四", "一丝", "疑似"]));
            if st == Status::Ready {
                assert_eq!(pick.as_deref(), Some("一丝"), "best=3 应选中候选 3");
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("100 次轮询内未 Ready");
    }

    #[test]
    fn rerank_gate_short_candidates_and_off() {
        let local = LocalLlm::new(Config::disabled());
        let (st, pick) = local.on_query_rerank("yisi", "", &cands(&["意思", "一四", "一丝"]));
        assert_eq!(st, Status::Off);
        assert_eq!(pick, None);
        let live = LocalLlm::new(live_cfg("http://127.0.0.1:1"));
        // 候选不足 min_candidates → Off（不打模型）
        let (st, _) = live.on_query_rerank("yisi", "", &cands(&["意思", "一四"]));
        assert_eq!(st, Status::Off);
    }

    #[test]
    fn rerank_garbage_is_negatively_cached() {
        let (url, count) = fake_llm(vec![chat("完全不是 JSON 的输出")]);
        let local = LocalLlm::new(live_cfg(&url));
        for _ in 0..100 {
            let (st, _) = local.on_query_rerank("yisi", "", &cands(&["a", "b", "c"]));
            if st == Status::Off {
                break; // 判负落缓存
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let before = count.load(Ordering::SeqCst);
        let (st, _) = local.on_query_rerank("yisi", "", &cands(&["a", "b", "c"]));
        assert_eq!(st, Status::Off, "判负后同输入直接 Off");
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(count.load(Ordering::SeqCst), before, "判负后不得再打模型");
    }

    #[test]
    fn transport_fail_breaker_opens_then_recovers() {
        // 死端点（不依赖 OS 对 ClosedPort 的 RST 行为：50ms 超时兜底）×1 败
        // 熔断 → Off；熔断时长 150ms 到期后恢复重试入队。
        let mut cfg = live_cfg("http://127.0.0.1:1");
        cfg.rerank_timeout = Duration::from_millis(50);
        cfg.breaker_fails = 1;
        let local = LocalLlm::new(cfg);
        let mut opened = false;
        for _ in 0..10 {
            let (st, _) = local.on_query_rerank("yisi", "", &cands(&["a", "b", "c"]));
            if st == Status::Off {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(opened, "端点不在时应快速全部 Off");
        std::thread::sleep(Duration::from_millis(200)); // breaker_open 150ms 到期
        let (st, _) = local.on_query_rerank("yisi", "", &cands(&["a", "b", "c"]));
        assert_eq!(st, Status::Pending, "熔断到期后应恢复入队");
    }

    #[test]
    fn slot_eviction_clears_inflight() {
        // 重排 A 入队 → 重排 B（不同键）顶掉 A → A 在途解除；A 重新查询
        // 重新入队，两任务都被模型处理过（计数 ≥2）。
        let (url, count) = fake_llm(vec![chat(r#"{"best": 1}"#)]);
        let local = LocalLlm::new(live_cfg(&url));
        let _ = local.on_query_rerank("yisi", "", &cands(&["a", "b", "c"]));
        let _ = local.on_query_rerank("shijian", "", &cands(&["a", "b", "c"]));
        std::thread::sleep(Duration::from_millis(120));
        let _ = local.on_query_rerank("yisi", "", &cands(&["a", "b", "c"]));
        for _ in 0..60 {
            if count.load(Ordering::SeqCst) >= 2 {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("被顶掉的任务应解除在途并重新触发（count={}）", count.load(Ordering::SeqCst));
    }

    #[test]
    fn conf_first_platform_wins() {
        let dir = std::env::temp_dir().join(format!("lingxi-local-conf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("local-llm.conf");
        std::fs::write(
            &path,
            "[第一]\n地址 = http://127.0.0.1:9001/v1/chat/completions\n模型 = first-model\n\n\
             [第二]\n地址 = http://127.0.0.1:9002\n",
        )
        .unwrap();
        let cfg = Config {
            chain_path: path.clone(),
            ..live_cfg("http://127.0.0.1:8080")
        };
        let p = current_platform(&cfg);
        assert_eq!(p.url, "http://127.0.0.1:9001/v1/chat/completions");
        assert_eq!(p.model, "first-model");
        // 文件缺失 → env 缺省
        let cfg2 = Config {
            chain_path: dir.join("missing.conf"),
            ..live_cfg("http://127.0.0.1:8080")
        };
        assert_eq!(current_platform(&cfg2).url, "http://127.0.0.1:8080");
    }

    #[test]
    fn prompt_contains_context_candidates_and_pinyin() {
        let p = rerank_prompt("yi si", "她脸上露出一丝微笑", &["意思".into(), "一四".into(), "一丝".into()]);
        assert!(p.contains("上下文：她脸上露出一丝微笑"));
        assert!(p.contains("输入拼音：yi si"));
        assert!(p.contains("1. 意思") && p.contains("2. 一四"));
        assert!(p.contains(r#""best""#), "JSON 协议指令必须在场");
    }
}
