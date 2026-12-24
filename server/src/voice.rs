//! 本地语音输入（2026-11 新增）：录音 → whisper.cpp 中文 ASR → 本机 llama.cpp 整理。
//!
//! 设计约束（与 ARCHITECTURE §11 一致）：
//! 1. 录音/ASR/LLM 全部在 server 侧、独立线程；addon 按键路径只发 start/stop/poll
//!    短请求，不等识别结果。
//! 2. ASR 运行时是**用户级**安装（scripts/install-voice.sh 解包 .deb + 模型），
//!    不新增系统包；缺失时语音功能整体禁用，纯拼音行为不变。
//! 3. LLM 整理失败/超时/输出不合格 → 回退到 ASR 原文，绝不把错误文本上屏。
//! 4. 不碰正在运行的 llama-server：只按 `LINGXI_LLM_URL`/`LINGXI_VOICE_LLM_URL`
//!    发普通 HTTP 请求，超时/失败静默降级。
//!
//! 状态机：Idle → Recording → Processing → Ready/Error →（poll 取走）Idle。
//! `poll` 对 Ready/Error 只交付一次；addon 取走后语音状态自动归零。

use crate::http;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// 录音采样率（whisper.cpp 要求 16kHz 单声道 16bit）。
const SAMPLE_RATE: u32 = 16_000;

/// P4 第二批: 编辑模式下可改写原文的最大长度（字符）。4B 模型 ctx 4K：
/// 原文 ~1000 字（输入侧）+ 2 倍输出上限 ~2100 token + prompt 开销，留有余量。
pub const MAX_EDIT_TARGET_CHARS: usize = 1000;
/// 录音上限封顶 230s：云端 ASR（MiMo）无显式时长限制，唯一硬限是 Base64
/// 编码后 ≤10MB；16k/mono/16bit WAV 码率 32KB/s，Base64 后 ≈234s 触顶，
/// 230s 留余量保证长音频请求一定能发出去。
const MAX_RECORD_MS_CAP: u64 = 230_000;
/// 按时长分流阈值：最终转写超过 60s 直接走云端 ASR（本地 whisper 留给
/// 1 分钟以内；流式预览照旧 30s 封顶，与分流无关）。
const CLOUD_ROUTE_MS: u64 = 60_000;
/// 长音频云端单次请求超时下限：音频越长云端推理越久，默认 25s 会把
/// 2-3 分钟的转写掐断在半路。取 max(本值, asr_timeout)。
const CLOUD_LONG_TIMEOUT: Duration = Duration::from_secs(60);

/// PCM 缓冲上限跟随录音上限（+1s 余量），防止无限录音吃内存；watchdog
/// 到 max_record 会自动 stop，此值只是最后一道防线（读线程继续丢弃超限块）。
fn pcm_cap_bytes(max_record: Duration) -> usize {
    (max_record.as_millis() as usize / 1000 + 1) * SAMPLE_RATE as usize * 2
}

#[derive(Clone, Debug)]
pub struct Config {
    pub enabled: bool,
    /// 未启用原因（启动日志/addon 提示用）。
    pub disabled_reason: Option<String>,
    pub asr_timeout: Duration,
    /// 录音设备；None = parec/arecord 默认设备（LINGXI_VOICE_RECORD_DEVICE）。
    pub record_device: Option<String>,
    /// 测试注入：用 `sh -c` 启动自定义录音命令（stdout 必须是 16k/mono/s16le raw）。
    pub record_cmd: Option<String>,
    /// 最长录音（LINGXI_VOICE_MAX_MS，默认 180s，封顶 230s=云端 Base64
    /// 10MB 硬限换算）；到时自动结束，addon/胶囊据此显示 已讲/上限。
    pub max_record: Duration,
    pub min_record: Duration,
    pub llm_url: String,
    /// 鉴权 key（LINGXI_VOICE_LLM_API_KEY，回落 LINGXI_LLM_API_KEY，仿 llm_url
    /// 回落链；默认空 = 不带鉴权头。云端 API 用，经 curl 传输见 https.rs）
    pub llm_api_key: String,
    /// 模型名（LINGXI_VOICE_LLM_MODEL，回落 LINGXI_LLM_MODEL；默认空 = 请求体
    /// 不带 model 字段与旧版一致。云端 OpenAI 兼容 API 的 model 必填）
    pub llm_model: String,
    /// 云端兜底链文件（LINGXI_VOICE_LLM_CHAIN，默认 ~/.config/lingxi/
    /// cloud-llm.conf，桌面快捷方式可编辑）。文件存在且含有效平台 → 整链
    /// 取代 llm_url 单端点（按序兜底，见 llm_chain.rs）；缺失/无有效平台 →
    /// 用 llm_url。每次调用前现读，改文件保存即生效，无需重启。
    pub chain_path: PathBuf,
    /// 云端语音识别兜底链文件（LINGXI_VOICE_ASR_CLOUD，默认 ~/.config/lingxi/
    /// cloud-asr.conf，同款节格式）：本地 whisper server 失败（或未配置本地
    /// 服务）后按序兜底（MiMo ASR 等 OpenAI 协议 input_audio 形态）；文件有效
    /// 时还放宽启用门（没有本地服务也能用语音，见 from_env）。只进最终转写，
    /// 不进流式增量（防每 2.2s 一次的云端调用）。
    pub asr_cloud_chain: PathBuf,
    pub llm_timeout: Duration,
    pub llm_disabled: bool,
    /// 调试：保留临时 WAV（LINGXI_VOICE_KEEP_WAV=1）。
    pub keep_wav: bool,
    /// 流式转写间隔毫秒（LINGXI_VOICE_PARTIAL_MS，默认 2200；0=关闭实时转写）。
    pub partial_ms: u64,
    /// S2 拼音引导（LINGXI_VOICE_PY_GUIDE，**默认关**）：整理 prompt 附转写
    /// 文本逐字读音。2026-11-05 4B 实测否决——同音错字的读音与错字自洽
    /// （零纠错信息量），注音段反而让整理全面变保守（同音纠错 0/4、口头语/
    /// 自我纠正规则执行退化，见 history/AI-S2-PYGUIDE.md（git 历史））；=1 显式开启仅供
    /// 复现实验。正解 = whisper-server n-best 独立拼音信号（另排期）。
    pub py_guide: bool,
    /// P4 常驻 ASR（里程碑 8）：whisper-server 基址的**非 conf 静态快照**
    /// （生产 = env LINGXI_VOICE_ASR_SERVER_URL 装机口径；测试 = 注入的假
    /// 地址）。12-24 语音页本地端点对齐轮起，实际转写地址每轮由
    /// [`asr_server_now`] 现读（input.conf「语音本地端点」> 本字段）——
    /// 改 conf 保存即生效，不须重启 server。
    pub asr_server: Option<String>,
    /// P4 口述标点（LINGXI_VOICE_DICT_PUNCT=0 关闭，默认开）：整理后的最终文本
    /// 把"逗号/句号/换行"等口述词映射成符号（规则层，不过 LLM）。
    pub dict_punct: bool,
    /// 静音自动停（LINGXI_VOICE_SILENCE_STOP_MS，**env 显式设置才记**）：
    /// 说话之后的连续静音达到该毫秒数自动结束录音进入识别（说完即停，
    /// 不必再按结束键）。只统计「开口之后」的静音——触发后先想再说不算
    /// （没开口就不会自动停）。2026-12-08 win 语音恢复（A24）随行新增，
    /// 当时缺省关；2026-12-22 两端对齐改为：env 显式值 > input.conf
    /// 「语音静音停毫秒」> 2000（win 同款缺省，None=env 未设走 conf 档位）。
    pub silence_stop_ms: Option<u64>,
    /// 静音判定阈值（LINGXI_VOICE_SILENCE_RMS，默认 0.012，0..1 归一 RMS）：
    /// 低于视为静音。麦克风增益差异大，太小如 0.002 会被底噪顶住、太大
    /// 会把小声说话当静音，实机不对再调。
    pub silence_rms: f32,
    /// 语音上屏编辑窗确认制（input.conf「语音编辑窗」；2026-12-24 起缺省
    /// 关=直投，conf 显式 1 = 转确认制）：普通听写完成若开则转 Confirming
    /// 弹助手窗，关则直投 Ready。启动期定性（from_env 读 input_conf；改后
    /// 重启 server 生效——测试可直写 false 隔离，进程级 env/OnceLock 全局
    /// 态不适合热检查）。
    pub editor_commit: bool,
    /// Ready 无人取件限期秒数（2026-12-23 实机楔死自愈：addon 轮询链断则
    /// ready 永挂——server 侧到期归 Idle。测试调小加速）。
    pub ready_expiry_secs: u64,
    /// 面板在线标志注入（A29，env `LINGXI_VOICE_PANEL`="0"/"1"，其余值忽
    /// 略）：强制覆盖 poll 的 panel（缺省按 voice_watch 订阅者推导）。
    /// E2E 确定性用——基线段=0 模拟无扩展环境（preedit 兜底口径）、面板
    /// 专项组=1 模拟胶囊在役；真机上 GNOME 扩展是常驻订阅者，不注入则
    /// 断言与扩展重连退避赛跑。生产不设此 env。
    pub panel_override: Option<bool>,
}

impl Config {
    pub fn from_env() -> Config {
        let llm_url = std::env::var("LINGXI_VOICE_LLM_URL")
            .or_else(|_| std::env::var("LINGXI_LLM_URL"))
            .unwrap_or_else(|_| "http://127.0.0.1:8080".to_string());
        let llm_api_key = std::env::var("LINGXI_VOICE_LLM_API_KEY")
            .or_else(|_| std::env::var("LINGXI_LLM_API_KEY"))
            .unwrap_or_default();
        let llm_model = std::env::var("LINGXI_VOICE_LLM_MODEL")
            .or_else(|_| std::env::var("LINGXI_LLM_MODEL"))
            .unwrap_or_default();

        let disabled_env = std::env::var("LINGXI_VOICE_DISABLED").is_ok_and(|v| v == "1");
        let asr_cloud_chain = std::env::var_os("LINGXI_VOICE_ASR_CLOUD")
            .map(PathBuf::from)
            .unwrap_or_else(default_asr_cloud_path);
        // 本地 ASR 端点（2026-12-24 主人拍板端点字段化；12-24 对齐轮起本处
        // 只存非 conf 快照 = env 显式（env.d 旧装机口径）/ None——conf
        // 「语音本地端点」热值由转写臂 asr_server_now 每轮现读压过本字段，
        // 改 conf 保存即生效不须重启；启用门同样按 conf 优先判定）。
        let asr_server = std::env::var("LINGXI_VOICE_ASR_SERVER_URL")
            .ok()
            .filter(|s| !s.trim().is_empty());
        // 启用门（2026-11-15 随 CLI 兜底层退役重写）：语音可用 = 有本地常驻
        // whisper-server 或云端识别链，二者齐备其一即可——server 不在跑时
        // 转写自动落云端，不再要求本地二进制/模型存在。
        // 2026-12-22「语音本地识别 = 0」视同没有本地服务（转写直走云端链；
        // 运行时转写臂另有同名热检查，本门只在启动期定性）。
        let asr_effective = if crate::input_conf::voice_local_asr() {
            pick_asr_server(crate::input_conf::voice_local_asr_url(), asr_server.clone())
        } else {
            None
        };
        let cloud_asr_ok = crate::llm_chain::load_file(&asr_cloud_chain).is_some();
        let (enabled, reason) = if disabled_env {
            (false, Some("LINGXI_VOICE_DISABLED=1".to_string()))
        } else if asr_effective.is_none() && !cloud_asr_ok {
            (
                false,
                Some(
                    "未配置本地 ASR 服务（LINGXI_VOICE_ASR_SERVER_URL），也无云端识别链\
                     （cloud-asr.conf）"
                        .to_string(),
                ),
            )
        } else {
            (true, None)
        };

        Config {
            enabled,
            disabled_reason: reason,
            asr_timeout: Duration::from_millis(env_u64("LINGXI_VOICE_ASR_TIMEOUT_MS", 25_000)),
            record_device: std::env::var("LINGXI_VOICE_RECORD_DEVICE")
                .ok()
                .filter(|s| !s.is_empty()),
            record_cmd: std::env::var("LINGXI_VOICE_RECORD_CMD").ok().filter(|s| !s.is_empty()),
            max_record: Duration::from_millis(
                env_u64("LINGXI_VOICE_MAX_MS", 180_000).clamp(300, MAX_RECORD_MS_CAP),
            ),
            min_record: Duration::from_millis(env_u64("LINGXI_VOICE_MIN_MS", 300)),
            llm_url,
            llm_api_key,
            llm_model,
            chain_path: std::env::var_os("LINGXI_VOICE_LLM_CHAIN")
                .map(PathBuf::from)
                .unwrap_or_else(default_chain_path),
            asr_cloud_chain,
            llm_timeout: Duration::from_millis(env_u64("LINGXI_VOICE_LLM_TIMEOUT_MS", 12_000)),
            llm_disabled: std::env::var("LINGXI_VOICE_LLM_DISABLED").is_ok_and(|v| v == "1"),
            keep_wav: std::env::var("LINGXI_VOICE_KEEP_WAV").is_ok_and(|v| v == "1"),
            partial_ms: env_u64("LINGXI_VOICE_PARTIAL_MS", 2_200),
            py_guide: std::env::var("LINGXI_VOICE_PY_GUIDE").map(|v| v == "1").unwrap_or(false),
            asr_server,
            dict_punct: std::env::var("LINGXI_VOICE_DICT_PUNCT")
                .map(|v| v != "0")
                .unwrap_or(true),
            silence_stop_ms: std::env::var("LINGXI_VOICE_SILENCE_STOP_MS")
                .ok()
                .and_then(|v| v.parse().ok()),
            silence_rms: std::env::var("LINGXI_VOICE_SILENCE_RMS")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| *v > 0.0)
                .unwrap_or(0.012),
            editor_commit: crate::input_conf::voice_editor(),
            ready_expiry_secs: 8,
            panel_override: std::env::var("LINGXI_VOICE_PANEL")
                .ok()
                .and_then(|v| match v.as_str() {
                    "0" => Some(false),
                    "1" => Some(true),
                    _ => None,
                }),
        }
    }
}

/// 本地 ASR 端点取值（纯函数，可测）：conf「语音本地端点」热值 >
/// 非 conf 静态快照（env 装机口径/测试注入）；空串视同未配置。
/// conf 优先 = 设置字段是用户显式意图，压过装机期遗留 env 行（win 同款
/// conf>env 口径）。
fn pick_asr_server(conf: Option<String>, fallback: Option<String>) -> Option<String> {
    conf.map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| fallback.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
}

/// 转写臂现役本地 ASR 端点：每次调用现读（input.conf 300ms 热重载进
/// Watch；未 init 的进程 conf 为 None → 回落快照）。
fn asr_server_now(cfg: &Config) -> Option<String> {
    pick_asr_server(crate::input_conf::voice_local_asr_url(), cfg.asr_server.clone())
}

/// 本地转写超时取值（纯函数，可测）：conf「语音本地超时毫秒」热值（>0
/// 才生效）> env/缺省 25000。云端臂各平台超时不归本档（识别超时列）。
fn pick_local_asr_timeout(conf_ms: Option<u64>, default: Duration) -> Duration {
    match conf_ms {
        Some(ms) if ms > 0 => Duration::from_millis(ms),
        _ => default,
    }
}

/// 转写臂现役本地超时：每次调用现读（缺省 = 启动期 env/25000 档位）。
fn local_asr_timeout(cfg: &Config) -> Duration {
    pick_local_asr_timeout(crate::input_conf::voice_local_asr_timeout_ms(), cfg.asr_timeout)
}

/// 用户级语音数据目录：$LINGXI_VOICE_DIR / $XDG_DATA_HOME/lingxi/voice /
/// ~/.local/share/lingxi/voice（windows: %LOCALAPPDATA%\lingxi\voice，见 paths.rs）。
pub fn voice_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("LINGXI_VOICE_DIR") {
        return PathBuf::from(dir);
    }
    crate::paths::data_dir().join("lingxi").join("voice")
}

/// 云端兜底链文件默认路径（from_env 与 main 启动日志共用；桌面快捷方式
/// 指向此文件，主人手动填 key）。
pub fn default_chain_path() -> PathBuf {
    crate::paths::config_dir().join("lingxi").join("cloud-llm.conf")
}

/// 云端语音识别兜底链文件默认路径（同款节格式，MiMo ASR 等）。
pub fn default_asr_cloud_path() -> PathBuf {
    crate::paths::config_dir().join("lingxi").join("cloud-asr.conf")
}

/// 语音 LLM 平台清单：兜底链文件有效 → 整链（按序兜底）；缺失/无有效平台 →
/// 单平台 env 端点（原行为）。
fn llm_platforms(cfg: &Config) -> Vec<crate::llm_chain::Platform> {
    match crate::llm_chain::load_file(&cfg.chain_path) {
        Some(list) => list,
        None => vec![crate::llm_chain::Platform {
            name: String::new(),
            url: cfg.llm_url.clone(),
            model: cfg.llm_model.clone(),
            api_key: cfg.llm_api_key.clone(),
            timeout: None,
            extra: None,
        }],
    }
}

/// 按兜底链顺序调用，首个"给出响应"的平台胜出。传输类失败（地址非法/
/// 连不上/超时/HTTP 错/响应非 JSON）换下一平台；响应到了但内容垃圾不算
/// 传输失败——那是模型质量问题，走既有 sanitize 语义当场回退。
/// 全部平台传输失败 → None。
pub(crate) fn llm_chat_chain(
    cfg: &Config,
    messages: &serde_json::Value,
    max_tokens: u64,
) -> Option<String> {
    for p in llm_platforms(cfg) {
        let label = if p.name.is_empty() { &p.url } else { &p.name };
        match llm_chat_one(&p, messages, max_tokens, cfg.llm_timeout) {
            Ok(c) => return Some(c),
            Err(e) => {
                eprintln!("lingxi-server: 语音整理平台 {label} 传输失败: {e}，换下一平台");
            }
        }
    }
    None
}

/// 单平台一次 chat 调用：构造请求体（model 非空才带字段）→ post_json_auth →
/// 解析 choices[0].message.content（缺失按空串，交上层 sanitize 判定）。
fn llm_chat_one(
    p: &crate::llm_chain::Platform,
    messages: &serde_json::Value,
    max_tokens: u64,
    default_timeout: Duration,
) -> Result<String, String> {
    let ep = http::parse_endpoint(&p.url)?;
    let mut v = json!({
        "messages": messages,
        "temperature": 0,
        "max_tokens": max_tokens,
        // 同 enhance llm_call：Qwen3 思考块吃预算且混入正文，per-request 钉死关
        "chat_template_kwargs": {"enable_thinking": false},
    });
    if !p.model.is_empty() {
        v["model"] = Value::String(p.model.clone());
    }
    // A7: 平台专属字段注入（DeepSeek/MiMo 关思考 thinking.type=disabled 等）
    crate::llm_chain::merge_extra(&mut v, p);
    let key = (!p.api_key.is_empty()).then_some(p.api_key.as_str());
    let timeout = p.timeout.unwrap_or(default_timeout);
    let resp = http::post_json_auth(&ep, "/v1/chat/completions", &v.to_string(), key, timeout)?;
    let val: serde_json::Value = serde_json::from_str(&resp).map_err(|_| "响应非 JSON".to_string())?;
    let content = val["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("")
        .to_string();
    if content.trim().is_empty() {
        // 空 content 按传输失败换下一平台（思考模型漏关思考/端点配错的典型
        // 形态）；非空垃圾仍走 sanitize 当场回退（模型质量问题，不换平台，
        // 11-05 口径不变）
        return Err("响应 content 为空".to_string());
    }
    Ok(content)
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Idle,
    Recording,
    Processing,
    /// 编辑窗确认制（2026-12-22 Linux 对齐 win 12-21 定案）：识别整理完成、
    /// 「语音编辑窗」开且非 F9 改写会话时不直投，转此态弹助手窗等确认。
    /// voice_confirm（改后文本）→ Ready；voice_cancel → Idle；助手异常退出
    /// → Error（「编辑窗已关闭，未上屏」，无静默丢弃路径）。
    Confirming,
    Ready,
    Error,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Idle => "idle",
            Phase::Recording => "recording",
            Phase::Processing => "processing",
            Phase::Confirming => "confirming",
            Phase::Ready => "ready",
            Phase::Error => "error",
        }
    }
}

/// `poll` 返回给 addon 的一次性快照。Ready/Error 交付后内部状态自动归 Idle。
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub state: String,
    pub text: String,
    pub raw: String,
    /// 录音/识别期间最新的流式转写文本（不 take，只读）。
    pub partial: String,
    pub error: String,
    pub elapsed_ms: u64,
    /// 最长录音时长（LINGXI_VOICE_MAX_MS）；addon/胶囊据此显示 已讲/上限。
    pub max_ms: u64,
    pub llm_used: bool,
    /// P4 第二批: 本会话是语音编辑（改写上一段）模式；addon 据此走替换路径。
    pub edit: bool,
    /// 语音多行提交开关（input.conf「语音多行提交」，2026-11-22，缺省开）：
    /// 开时 addon 摊开提交保留整理输出分行（40ms/段独立成帧），0 压平单行。
    pub multiline_commit: bool,
    /// 编辑窗确认制开关（input.conf「语音编辑窗」，随 poll 下发 addon）：
    /// 失焦/切窗时 addon 据此决定 processing 会话存活（开=存活，ready 转
    /// confirming 弹编辑窗）或取消（关=直投路径，防错窗上屏）。2026-12-24
    /// 起缺省关（直投）。
    pub editor_commit: bool,
    /// 录音中最新块 RMS 电平（0..1 归一 = rms/32768.0，与静音阈值同量纲）。
    /// win 候选窗浮标音量条消费（2026-12-20，参考 WowType 浮条）；Linux
    /// addon 不读此键，watch 面板仍走 level 事件流。
    pub level_rms: f32,
    /// 面板在线标志（A29，2026-12-23）：voice_watch 有订阅者（GNOME 胶囊
    /// 扩展等）= true。addon 据此把会话态 preedit 全让给胶囊——文本框零
    /// 提示（win「胶囊缺席才回退候选窗浮标」同款）；面板缺席才回落
    /// preedit 兜底（无扩展/classicui 环境语音不盲飞）。
    pub panel: bool,
}

struct State {
    phase: Phase,
    generation: u64,
    text: String,
    raw: String,
    /// 流式转写当前文本（watch 面板与 preedit 共用；新会话清空）。
    partial: String,
    error: String,
    started: Option<Instant>,
    elapsed_ms: u64,
    llm_used: bool,
    /// P4 第二批: 语音编辑模式待改写的原文（上一段上屏全文）；None = 普通语音。
    edit_target: Option<String>,
    /// Confirming 态的页脚目标（addon 随 poll 捎带的焦点程序名；watch 事件
    /// 下发助手窗实时显示「Enter 上屏 → …」）。Wayland 拿不到窗口标题，
    /// 用程序名近似。
    target: String,
}

impl Default for State {
    fn default() -> Self {
        State {
            phase: Phase::Idle,
            generation: 0,
            text: String::new(),
            raw: String::new(),
            partial: String::new(),
            error: String::new(),
            started: None,
            elapsed_ms: 0,
            llm_used: false,
            edit_target: None,
            target: String::new(),
        }
    }
}

struct Inner {
    state: State,
    recorder: Option<Recorder>,
    /// Confirming 态的编辑窗助手子进程（launch_editor 存入；confirm/cancel/
    /// 异常退出看门狗消费）。cancel 会话时杀掉（窗口即关，丢弃未确认文本）。
    confirm_child: Option<Child>,
    /// voice_watch 推送流的订阅者（GNOME 扩展悬浮面板等）；send 失败即剔除。
    watchers: Vec<(usize, mpsc::Sender<String>)>,
    watch_next_id: usize,
}

/// 一次录音。reader 线程持续读 stdout 并追加到共享 PCM 缓冲；stop/cancel 时
/// kill 子进程再 join。
struct Recorder {
    child: Child,
    /// reader 线程持续追加的 PCM；流式转写/电平事件也读它。
    pcm: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
    /// setsid 启动后的进程组 id；用于连同 shell 的孙进程一起结束（unix）。
    #[cfg(unix)]
    pgid: Option<i32>,
    started: Instant,
}

// 直接声明 libc kill（不引入 libc crate）：结束 setsid 进程组时用（unix）。
#[cfg(unix)]
extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

impl Recorder {
    /// 结束录音，返回 PCM 字节与实际录音时长（毫秒）。
    fn finish(mut self) -> (Vec<u8>, u64) {
        // unix: setsid 进程组整组结束（先 SIGTERM 后 SIGKILL），确保 shell
        // 孙进程也退出、reader 能见 EOF；windows: 自定义录音命令经 cmd /C
        // 启动，kill 只杀 cmd——孙进程（真正的录音器）孤儿化并持有 stdout
        // 写句柄，reader 永远等不到 EOF → join 死锁。taskkill /T 整树强杀
        // （System32 自带；2026-11-04 语音首版踩坑，Linux 侧重写时曾丢失）。
        #[cfg(unix)]
        if let Some(pgid) = self.pgid {
            unsafe {
                kill(-pgid, 15); // SIGTERM：先礼
            }
        }
        #[cfg(not(unix))]
        {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &self.child.id().to_string(), "/T", "/F"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .creation_flags(0x08000000) // CREATE_NO_WINDOW，防闪黑框
                .status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        #[cfg(unix)]
        if let Some(pgid) = self.pgid {
            unsafe {
                kill(-pgid, 9); // SIGKILL：确保孙进程也退出，reader 能见 EOF
            }
        }
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
        let pcm = std::mem::take(&mut *self.pcm.lock().unwrap());
        let elapsed = self.started.elapsed().as_millis() as u64;
        (pcm, elapsed)
    }
}

struct Shared {
    cfg: Config,
    inner: Mutex<Inner>,
    /// S2: 拼音引导（转写文本逐字读音标注器；None = 未接线，prompt 无注音段）。
    /// 由 main.rs 用词库 Engine::annotate_pinyin 注入。
    pinyin: Option<Arc<dyn Fn(&str) -> Option<String> + Send + Sync>>,
    /// N3: 先检后纠门（词面覆盖率检 + LLM 纠；None = 未接线，出口零行为变化）。
    /// 由 main.rs 按 LINGXI_VOICE_POST_FIX=1 构建。
    postfix: Option<Arc<crate::postfix::Checker>>,
    /// 静音自动停的活动跟踪（reader 线程更新，看门狗线程读；新会话清零）。
    /// 独立小锁不放 Inner：reader 线程已在 pcm 锁临界区外，避免与持 inner
    /// 的路径交叉嵌套。
    vad: Mutex<VadTrack>,
    /// 录音中最新块 RMS 电平 0..1 归一（reader 线程高频写，poll 低频读）。
    /// 同 vad 走独立小锁，避免与 inner 交叉嵌套。
    level: Mutex<f32>,
    /// generation 的原子镜像：worker 在转写/整理各阶段之间查它，发现会话
    /// 已被 cancel/新 start 接管即中止剩余阶段——已取消的音频不再上传云端
    /// ASR、不再跑整理链（此前 cancel 只在 worker 跑完后于尾部丢弃结果，
    /// 白跑全程还占 whisper-server 单队列、把已取消的语音送出网）。
    abort_gen: AtomicU64,
}

/// 一次录音会话的「开口/静音」活动跟踪（A24 静音自动停）。
#[derive(Default)]
struct VadTrack {
    /// 本会话累计「有声块」时长（毫秒）。没开口永不自动停——触发后先想再说
    /// 是常态，不能把「思考静音」当「说完」。累计达 VAD_SPEAK_ARM_MS 才算
    /// 真开口：单块 64ms RMS 超阈就锁存会把开场一声点击/咳嗽/远处人声当
    /// 开口，2s 后自动停出空结果。
    spoken_ms: u64,
    /// 当前静音段的起点；Some 且开口已武装时由看门狗判停。
    silence_since: Option<Instant>,
}

/// 「真开口」武装阈值：累计有声时长达到此值才参与静音判停（约 3 个 64ms 块）。
const VAD_SPEAK_ARM_MS: u64 = 150;

/// reader 线程逐块回调：按 RMS 更新开口/静音标记（纯逻辑，单测覆盖）。
fn vad_update(vad: &mut VadTrack, rms: f32, threshold: f32, now: Instant, block_ms: u64) {
    if rms >= threshold {
        vad.spoken_ms += block_ms;
        vad.silence_since = None;
    } else if vad.silence_since.is_none() {
        vad.silence_since = Some(now);
    }
}

/// 看门狗判定：开口武装 + 静音段达到 stop_ms → 结束录音（纯逻辑，单测覆盖）。
fn vad_should_stop(vad: &VadTrack, stop_ms: u64, now: Instant) -> bool {
    if stop_ms == 0 || vad.spoken_ms < VAD_SPEAK_ARM_MS {
        return false;
    }
    vad.silence_since
        .is_some_and(|t| now.duration_since(t).as_millis() as u64 >= stop_ms)
}

impl Shared {
    /// 广播一行 JSON 事件给所有 watcher；对端断开（send 失败）即剔除。
    fn broadcast(&self, line: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.watchers.retain(|(_, tx)| tx.send(line.to_string()).is_ok());
    }

    fn start(self: &Arc<Self>, edit_target: Option<&str>) -> Result<(), String> {
        if !self.cfg.enabled {
            return Err(self
                .cfg
                .disabled_reason
                .clone()
                .unwrap_or_else(|| "语音输入未启用".to_string()));
        }
        // 编辑模式预检：目标空/超长/无 LLM 都在启动录音前拒绝（addon 侧同款
        // 预检是快路径，这里是权威口径——直接 IPC 也不放行）。
        let edit_target = match edit_target {
            Some(t) => {
                let t = t.trim();
                if t.is_empty() {
                    return Err("没有可改写的上一段文本".to_string());
                }
                if t.chars().count() > MAX_EDIT_TARGET_CHARS {
                    return Err(format!(
                        "上一段太长（>{} 字），暂不支持改写",
                        MAX_EDIT_TARGET_CHARS
                    ));
                }
                if self.cfg.llm_disabled {
                    return Err("语音编辑需要 LLM，当前 LLM 已关闭".to_string());
                }
                Some(t.to_string())
            }
            None => None,
        };
        let gen0 = {
            let inner = self.inner.lock().unwrap();
            match inner.state.phase {
                Phase::Recording => return Ok(()),
                Phase::Processing => return Err("正在识别上一段语音，请稍候".to_string()),
                // 编辑窗确认中不开新会话（win 同款互斥：单例编辑窗一份文本，
                // 新会话会覆盖未确认草稿；addon 侧 confirming 亦忽略触发键）
                Phase::Confirming => {
                    return Err("编辑窗待确认（Enter 上屏 / Esc 取消）后再说下一段".to_string())
                }
                _ => {}
            }
            inner.state.generation
        };
        // 启动录音必须放锁后再做：spawn_recorder 内含 100ms 早期失败探测，
        // 且 reader 线程一读到数据就 broadcast（要拿同一把 inner 锁）。持锁启动
        // 轻则阻塞 reader 首批电平事件，重则死锁——录音进程"先写一段数据再
        // 立刻退出"时，早期探测 join 等 reader、reader 等 inner 锁、锁在
        // 本函数手上（回归测试 burst_then_exit_recorder_does_not_deadlock 钉死）。
        let recorder = spawn_recorder(self)?;
        let mut inner = self.inner.lock().unwrap();
        // 双检：放锁窗口内被并发 start/cancel 接管（generation 变化）则丢弃
        // 本次录音。丢弃路径同样要先放锁再 finish（finish 会 join reader）。
        if inner.state.generation != gen0 {
            drop(inner);
            // finish（taskkill /T + wait + join reader）可能秒级阻塞甚至长期
            // 不返回（孙进程漏杀持 stdout）：丢后台收尸，不占 IPC 连接线程
            // （cancel 同口径——阻塞点落在连接线程会冻结前端全部事务）。
            let _ = thread::Builder::new()
                .name("lingxi-voice-reap".into())
                .spawn(move || {
                    let _ = recorder.finish();
                });
            return Ok(()); // 已有会话在跑/刚被取消，等价于幂等语义
        }
        inner.state.generation = gen0.wrapping_add(1);
        let gen = inner.state.generation;
        self.abort_gen.store(gen, Ordering::Relaxed);
        inner.state.phase = Phase::Recording;
        inner.state.text.clear();
        inner.state.raw.clear();
        inner.state.partial.clear();
        inner.state.error.clear();
        inner.state.target.clear();
        inner.state.started = Some(Instant::now());
        inner.state.elapsed_ms = 0;
        inner.state.llm_used = false;
        let is_edit = edit_target.is_some();
        inner.state.edit_target = edit_target;
        inner.recorder = Some(recorder);
        drop(inner);
        // A24 静音自动停：新会话清零活动跟踪（spoke/静音段都归零）。
        *self.vad.lock().unwrap() = VadTrack::default();
        // 静音自动停看门狗（档位 >0 才启）：说话之后的连续静音达到阈值自动
        // stop()，与最长录音看门狗同款互斥判活（generation）。档位解析
        // （2026-12-22 两端对齐）：env LINGXI_VOICE_SILENCE_STOP_MS 显式值 >
        // input.conf「语音静音停毫秒」> 2000（win 同款；win 拉起注入 env 2000
        // 不受影响，Linux 缺省 2000 现役化，0=关）。会话开始时现读 conf=改完
        // 即生效，不用重启 server。
        let stop_ms = self
            .cfg
            .silence_stop_ms
            .unwrap_or_else(crate::input_conf::voice_silence_stop_ms);
        if stop_ms > 0 {
            let shared = self.clone();
            thread::Builder::new()
                .name("lingxi-voice-silence".into())
                .spawn(move || {
                    loop {
                        thread::sleep(Duration::from_millis(200));
                        let live = {
                            let inner = shared.inner.lock().unwrap();
                            inner.state.phase == Phase::Recording
                                && inner.state.generation == gen
                        };
                        if !live {
                            return;
                        }
                        if vad_should_stop(&shared.vad.lock().unwrap(), stop_ms, Instant::now()) {
                            eprintln!("lingxi-server: 语音静音达到 {}ms，自动结束", stop_ms);
                            let _ = shared.stop();
                            return;
                        }
                    }
                })
                .ok();
        }
        // max_ms 随事件下发（客户端不知道 LINGXI_VOICE_MAX_MS，用于已讲/上限显示）；
        // 普通语音仍无 mode 字段（胶囊据此判别改写徽标）。
        let mut ev = json!({
            "type": "phase",
            "phase": "recording",
            "max_ms": self.cfg.max_record.as_millis() as u64,
        });
        if is_edit {
            ev["mode"] = json!("edit");
        }
        self.broadcast(&ev.to_string());

        // 超时自动停止：addon 忘了按 Alt+Space 也不会无限录。
        let shared = self.clone();
        let max = self.cfg.max_record;
        thread::Builder::new()
            .name("lingxi-voice-watch".into())
            .spawn(move || {
                thread::sleep(max);
                let should = {
                    let inner = shared.inner.lock().unwrap();
                    inner.state.phase == Phase::Recording && inner.state.generation == gen
                };
                if should {
                    eprintln!("lingxi-server: 语音达到最长录音时间，自动结束");
                    let _ = shared.stop();
                }
            })
            .ok();
        // 流式转写调度：录音期间周期性增量识别，驱动悬浮面板实时文字。
        if self.cfg.partial_ms > 0 {
            let shared = self.clone();
            let interval = Duration::from_millis(self.cfg.partial_ms.max(500));
            thread::Builder::new()
                .name("lingxi-voice-partial".into())
                .spawn(move || partial_loop(shared, gen, interval))
                .ok();
        }
        Ok(())
    }

    fn stop(self: &Arc<Self>) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap();
        match inner.state.phase {
            Phase::Recording => {}
            // 最长录音看门狗可能已自动结束/已出结果：再按热键当作“去取结果”，
            // 不报错，addon 下一步 poll 会拿到 ready/error。
            Phase::Processing | Phase::Ready | Phase::Error => return Ok(()),
            // 确认中：结束键无意义（文本在编辑窗里，Enter/Esc 才是出路）
            Phase::Confirming => {
                return Err("编辑窗待确认（Enter 上屏 / Esc 取消）".to_string())
            }
            Phase::Idle => return Err("当前没有在录音".to_string()),
        }
        let Some(recorder) = inner.recorder.take() else {
            return Err("录音状态异常（缺少录音句柄）".to_string());
        };
        inner.state.phase = Phase::Processing;
        inner.state.started = Some(Instant::now());
        let gen = inner.state.generation;
        let edit_target = inner.state.edit_target.clone();
        drop(inner);
        if edit_target.is_some() {
            self.broadcast(&json!({"type":"phase","phase":"processing","mode":"edit"}).to_string());
        } else {
            self.broadcast(&json!({"type":"phase","phase":"processing"}).to_string());
        }

        let shared = self.clone();
        let spawned = thread::Builder::new()
            .name("lingxi-voice-worker".into())
            .spawn(move || {
                let (pcm, rec_ms) = recorder.finish();
                let result = process_pcm(
                    &shared.cfg,
                    &pcm,
                    rec_ms,
                    gen,
                    &shared.abort_gen,
                    shared.pinyin.as_deref(),
                    shared.postfix.as_deref(),
                    edit_target.as_deref(),
                );
                let mut inner = shared.inner.lock().unwrap();
                if inner.state.generation != gen || inner.state.phase != Phase::Processing {
                    return; // cancel/新录音已接管，丢弃过期结果
                }
                inner.state.elapsed_ms = rec_ms;
                match result {
                    Ok((text, raw, used_llm)) => {
                        // 编辑窗确认制（2026-12-22 两端对齐；2026-12-24 起
                        // cfg.editor_commit 缺省关=直投，conf 显式「语音
                        // 编辑窗 = 1」才转 Confirming 弹助手窗）：助手缺失/
                        // 启动失败回退 Ready 直投（addon 无感）。F9 改写会
                        // 话不接编辑窗（原地替换依赖原 IC surrounding text，
                        // 且失败即不动的语义与确认制正交）。
                        if edit_target.is_none() && shared.cfg.editor_commit {
                            inner.state.text = text.clone();
                            inner.state.raw = raw.clone();
                            inner.state.llm_used = used_llm;
                            inner.state.error.clear();
                            inner.state.partial.clear();
                            inner.state.phase = Phase::Confirming;
                            drop(inner);
                            return match shared.launch_editor(&text, gen) {
                                Ok(()) => {}
                                Err(e) => {
                                    eprintln!(
                                        "lingxi-server: 语音编辑窗启动失败（{e}），回退直投"
                                    );
                                    let mut inner = shared.inner.lock().unwrap();
                                    if inner.state.generation == gen
                                        && inner.state.phase == Phase::Confirming
                                    {
                                        inner.state.phase = Phase::Ready;
                                        drop(inner);
                                        shared.arm_ready_expiry(gen);
                                        let ev = json!({
                                            "type": "final",
                                            "text": text,
                                            "raw": raw,
                                            "llm_used": used_llm,
                                        });
                                        shared.broadcast(&ev.to_string());
                                    }
                                }
                            };
                        }
                        inner.state.phase = Phase::Ready;
                        inner.state.text = text.clone();
                        inner.state.raw = raw.clone();
                        inner.state.llm_used = used_llm;
                        inner.state.error.clear();
                        drop(inner);
                        shared.arm_ready_expiry(gen);
                        let mut ev = json!({"type":"final","text":text,"raw":raw,"llm_used":used_llm});
                        if edit_target.is_some() {
                            ev["mode"] = json!("edit");
                        }
                        shared.broadcast(&ev.to_string());
                    }
                    Err(e) => {
                        inner.state.phase = Phase::Error;
                        inner.state.error = e.clone();
                        inner.state.text.clear();
                        inner.state.raw.clear();
                        drop(inner);
                        shared.broadcast(&json!({"type":"error","error":e}).to_string());
                    }
                }
            });
        if let Err(e) = spawned {
            // 线程起不来时相位已置 Processing——不回滚就永远卡在「处理中」
            // （再按热键走 Ok 短路，poll 永无 ready/error，2026-12-09 复核 P2）。
            let msg = format!("启动识别线程失败: {e}");
            let mut inner = self.inner.lock().unwrap();
            if inner.state.generation == gen && inner.state.phase == Phase::Processing {
                inner.state.phase = Phase::Error;
                inner.state.error = msg.clone();
                drop(inner);
                self.broadcast(&json!({"type":"error","error":msg}).to_string());
            }
            return Err(msg);
        }
        Ok(())
    }

    fn cancel(&self) {
        let (recorder, confirm_child, new_gen) = {
            let mut inner = self.inner.lock().unwrap();
            inner.state.generation = inner.state.generation.wrapping_add(1);
            let new_gen = inner.state.generation;
            inner.state.phase = Phase::Idle;
            inner.state.text.clear();
            inner.state.raw.clear();
            inner.state.error.clear();
            inner.state.started = None;
            inner.state.elapsed_ms = 0;
            inner.state.llm_used = false;
            inner.state.edit_target = None;
            inner.state.target.clear();
            (
                inner.recorder.take(),
                inner.confirm_child.take(),
                new_gen,
            )
        };
        self.abort_gen.store(new_gen, Ordering::Relaxed);
        if let Some(rec) = recorder {
            // 后台收尸（理由见 start 丢弃路径）：finish 可能秒级阻塞，从
            // IPC 连接线程摘走。spawn 失败（线程资源耗尽）退化为子进程
            // 泄漏——概率远小于把连接线程卡死。
            let _ = thread::Builder::new()
                .name("lingxi-voice-reap".into())
                .spawn(move || {
                    let _ = rec.finish();
                });
        }
        if let Some(mut child) = confirm_child {
            // 编辑窗确认中取消（Esc/被接管）：杀助手=窗口即关、未确认文本
            // 丢弃（显式取消语义）。后台收尸同上。
            let _ = thread::Builder::new()
                .name("lingxi-voice-edreap".into())
                .spawn(move || {
                    let _ = child.kill();
                    let _ = child.wait();
                });
        }
        self.broadcast(&json!({"type":"idle"}).to_string());
    }

    /// poll（addon 120ms 轮询）。`focus` = addon 捎带的当前焦点程序名
    /// （Confirming 态收下更新页脚目标，变化即广播 watch 事件；其余态忽略）。
    /// Ready 无人取件限期（2026-12-23 实机楔死自愈）：addon 轮询链一旦断掉
    /// （跨 IC reset 杀链类事故），ready 永挂——这段结果永远无人取，还占着
    /// 会话态。server 侧到期归 Idle（文本就地丢弃，不落盘不打印——隐私红线），
    /// watch 流播 idle 让胶囊/页脚一并收场。generation 复查防误伤新会话。
    fn arm_ready_expiry(self: &Arc<Self>, gen: u64) {
        let expiry = Duration::from_secs(self.cfg.ready_expiry_secs.max(1));
        let shared = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("voice-ready-expiry".into())
            .spawn(move || {
                thread::sleep(expiry);
                let mut inner = shared.inner.lock().unwrap();
                if inner.state.generation == gen
                    && inner.state.phase == Phase::Ready
                {
                    inner.state.phase = Phase::Idle;
                    inner.state.text.clear();
                    inner.state.raw.clear();
                    inner.state.partial.clear();
                    inner.state.edit_target = None;
                    inner.state.target.clear();
                    drop(inner);
                    shared.broadcast(&json!({"type": "idle"}).to_string());
                    eprintln!("lingxi-server: 语音结果无人取件，限期归 idle");
                }
            });
        if let Err(e) = spawned {
            eprintln!("lingxi-server: ready 限期线程启动失败: {e}");
        }
    }

    fn poll_with_target(&self, focus: Option<&str>) -> Status {
        let mut inner = self.inner.lock().unwrap();
        // 面板在线标志（A29，2026-12-23）：watch 订阅者非空 = 胶囊在役；
        // LINGXI_VOICE_PANEL="0"/"1" 注入强制覆盖（E2E 确定性，见 Config）。
        // 订阅登记/注销与断线剔除都持有同一把 inner 锁；先于 st 的可变
        // 借用取走，避免 E0502。
        let panel_online =
            self.cfg.panel_override.unwrap_or(!inner.watchers.is_empty());
        let st = &mut inner.state;
        let mut out = Status {
            state: st.phase.as_str().to_string(),
            elapsed_ms: st.elapsed_ms,
            llm_used: st.llm_used,
            edit: st.edit_target.is_some(),
            multiline_commit: crate::input_conf::voice_multiline(),
            editor_commit: crate::input_conf::voice_editor(),
            ..Default::default()
        };
        out.partial = st.partial.clone();
        out.max_ms = self.cfg.max_record.as_millis() as u64;
        out.level_rms = *self.level.lock().unwrap();
        out.panel = panel_online;
        // Confirming 态接收页脚目标更新（先记，放锁后广播，同 emit_idle 纪律）。
        let mut target_dirty: Option<String> = None;
        if let Some(t) = focus {
            if st.phase == Phase::Confirming && st.target != t {
                st.target.clear();
                st.target.push_str(t);
                target_dirty = Some(t.to_string());
            }
        }
        // Ready/Error 交付后归 Idle 要广播 idle；但 broadcast 自身要拿同一把锁，
        // 不能在持有 inner 时调用（同线程重入死锁）——先记标志，放锁后再广播。
        let mut emit_idle = false;
        match st.phase {
            Phase::Ready => {
                out.text = std::mem::take(&mut st.text);
                out.raw = std::mem::take(&mut st.raw);
                st.partial.clear();
                out.partial.clear();
                st.phase = Phase::Idle;
                st.llm_used = false;
                st.edit_target = None; // 已交付，随会话结束（out.edit 已快照）
                st.target.clear();
                emit_idle = true;
            }
            Phase::Error => {
                out.error = std::mem::take(&mut st.error);
                out.state = "error".to_string();
                st.partial.clear();
                out.partial.clear();
                st.phase = Phase::Idle;
                st.edit_target = None;
                st.target.clear();
                emit_idle = true;
            }
            Phase::Recording | Phase::Processing => {
                if let Some(t0) = st.started {
                    out.elapsed_ms = t0.elapsed().as_millis() as u64;
                }
            }
            // 确认中：不交付（文本等 voice_confirm 改后版本），addon 继续轮询
            Phase::Confirming => {}
            Phase::Idle => {}
        }
        drop(inner);
        if let Some(t) = target_dirty {
            self.broadcast(
                &json!({"type":"phase","phase":"confirming","target":t}).to_string(),
            );
        }
        if emit_idle {
            self.broadcast(&json!({"type":"idle"}).to_string());
        }
        out
    }

    /// 兼容包装（测试与旧调用方）：不捎带焦点目标。
    fn poll(&self) -> Status {
        self.poll_with_target(None)
    }

    /// 编辑窗确认制：助手回传改后文本 → Ready（addon 轮询取走上屏）。
    /// 空文本确认 = 取消（win 同款：空注入是假成功）。仅 Confirming 态有效。
    fn confirm(self: &Arc<Self>, text: &str) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap();
        if inner.state.phase != Phase::Confirming {
            return Err("当前没有待确认的语音".to_string());
        }
        let trimmed = text.trim();
        if trimmed.is_empty() {
            drop(inner);
            self.cancel();
            return Ok(());
        }
        inner.state.text = trimmed.to_string();
        inner.state.phase = Phase::Ready;
        let gen = inner.state.generation;
        drop(inner);
        self.arm_ready_expiry(gen);
        Ok(())
    }

    /// 编辑窗助手进程解析：LINGXI_VOICE_EDITOR env（测试注入桩）> PATH 的
    /// lingxi-voice-editor > 语音数据目录。缺失 = None（worker 回退 Ready
    /// 直投，addon 无感——对齐 win「编辑窗缺席直注入」降级）。
    fn editor_command() -> Option<PathBuf> {
        if let Some(p) = std::env::var_os("LINGXI_VOICE_EDITOR") {
            let p = PathBuf::from(p);
            if !p.as_os_str().is_empty() {
                return Some(p);
            }
        }
        // PATH 查找仅 unix（which 助手 unix-only；win 无 server 侧助手，
        // 查找恒 None，走设计内「缺失 → Ready 直投」降级——win 编辑窗由
        // 前端 PIME 模块实现，不经 server launch_editor）
        #[cfg(unix)]
        if let Some(p) = which("lingxi-voice-editor") {
            return Some(p);
        }
        let p = voice_dir().join("lingxi-voice-editor");
        p.is_file().then_some(p)
    }

    /// 拉起编辑窗助手（worker 的 Confirming 转入路径；会话代 gen 已随
    /// Confirming 落定）。文本经 stdin 管道传入（不落盘、不进 argv）。
    /// 成功 = Confirming 态在屏，广播 confirming 事件 + 助手退出看门狗。
    /// 助手 stderr 落 `~/.local/state/lingxi/voice-editor.log`（追加，
    /// >1MiB 启动时截断）——助手崩溃/取焦失败的第一取证点（首版 GTK
    /// gi 版本冲突秒退就是这里排出来的）。
    fn launch_editor(self: &Arc<Self>, text: &str, gen: u64) -> Result<(), String> {
        let prog = Self::editor_command()
            .ok_or_else(|| "未找到语音编辑窗助手（lingxi-voice-editor）".to_string())?;
        let log_path = crate::paths::state_dir()
            .join("lingxi")
            .join("voice-editor.log");
        if let Some(dir) = log_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(meta) = std::fs::metadata(&log_path) {
            if meta.len() > 1024 * 1024 {
                let _ = std::fs::remove_file(&log_path); // 追加前截断防涨
            }
        }
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .ok();
        let mut cmd = Command::new(&prog);
        cmd.stdin(Stdio::piped()).stdout(Stdio::null());
        match log {
            Some(f) => {
                cmd.stderr(Stdio::from(f));
            }
            None => {
                cmd.stderr(Stdio::null());
            }
        }
        let mut child = cmd.spawn().map_err(|e| format!("启动 {:?}: {e}", prog))?;
        // stdin 写放独立线程：文本可能超管道缓冲，不能占调用线程；写完
        // drop = EOF，助手读到全文再开窗。
        if let Some(mut sin) = child.stdin.take() {
            let text = text.to_string();
            let _ = thread::Builder::new()
                .name("lingxi-voice-edfeed".into())
                .spawn(move || {
                    let _ = sin.write_all(text.as_bytes());
                });
        }
        let target = {
            let mut inner = self.inner.lock().unwrap();
            if inner.state.generation != gen || inner.state.phase != Phase::Confirming {
                // 间隙被 cancel/接管：杀掉刚起的助手，按取消处理（不广播）
                let mut c = child;
                drop(inner);
                let _ = thread::Builder::new()
                    .name("lingxi-voice-edreap".into())
                    .spawn(move || {
                        let _ = c.kill();
                        let _ = c.wait();
                    });
                return Ok(());
            }
            let t = inner.state.target.clone();
            inner.confirm_child = Some(child);
            t
        };
        self.broadcast(
            &json!({"type":"phase","phase":"confirming","target":target}).to_string(),
        );
        // 助手异常退出看门狗：Confirming 中进程没了（崩溃/被杀，非 confirm/
        // cancel 正常路径）→ 明示错误，不留静默丢失。正常 confirm/cancel 后
        // 助手退出时本态已变，此处只清句柄。
        let shared = self.clone();
        let _ = thread::Builder::new()
            .name("lingxi-voice-edwatch".into())
            .spawn(move || loop {
                thread::sleep(Duration::from_millis(200));
                let done = {
                    let mut inner = shared.inner.lock().unwrap();
                    match inner.confirm_child.as_mut() {
                        Some(c) => c.try_wait().ok().flatten(),
                        None => return, // 已被 cancel 摘走
                    }
                };
                if done.is_some() {
                    let mut inner = shared.inner.lock().unwrap();
                    inner.confirm_child = None;
                    let live = inner.state.phase == Phase::Confirming
                        && inner.state.generation == gen;
                    if live {
                        const MSG: &str = "语音编辑窗已关闭，未上屏";
                        inner.state.phase = Phase::Error;
                        inner.state.error = MSG.to_string();
                        inner.state.text.clear();
                        inner.state.raw.clear();
                        drop(inner);
                        shared.broadcast(&json!({"type":"error","error":MSG}).to_string());
                    }
                    return;
                }
            });
        Ok(())
    }
}

pub struct VoiceEngine {
    shared: Arc<Shared>,
}

impl VoiceEngine {
    pub fn new(cfg: Config) -> VoiceEngine {
        VoiceEngine::with_helpers(cfg, None, None)
    }

    /// S2: 携带拼音引导标注器（词库字表反查，main.rs 注入；None = 无注音段）。
    pub fn with_pinyin(
        cfg: Config,
        pinyin: Option<Arc<dyn Fn(&str) -> Option<String> + Send + Sync>>,
    ) -> VoiceEngine {
        VoiceEngine::with_helpers(cfg, pinyin, None)
    }

    /// N3: 完整装配（pinyin 标注器 + postfix 先检后纠门，均 None = 无）。
    pub fn with_helpers(
        cfg: Config,
        pinyin: Option<Arc<dyn Fn(&str) -> Option<String> + Send + Sync>>,
        postfix: Option<Arc<crate::postfix::Checker>>,
    ) -> VoiceEngine {
        if cfg.enabled {
            eprintln!(
                "lingxi-server: 语音输入已启用（本地 ASR {}，云端识别链 {}{}）",
                asr_server_now(&cfg).as_deref().unwrap_or("未配置"),
                if crate::llm_chain::load_file(&cfg.asr_cloud_chain).is_some() {
                    "在场"
                } else {
                    "无"
                },
                if cfg.llm_disabled { "，LLM 整理已关闭" } else { "，LLM 整理开启" }
            );
        } else if let Some(reason) = &cfg.disabled_reason {
            eprintln!("lingxi-server: 语音输入未启用：{reason}");
        }
        VoiceEngine {
            shared: Arc::new(Shared {
                cfg,
                inner: Mutex::new(Inner {
                    state: State::default(),
                    recorder: None,
                    confirm_child: None,
                    watchers: Vec::new(),
                    watch_next_id: 0,
                }),
                pinyin,
                postfix,
                vad: Mutex::new(VadTrack::default()),
                level: Mutex::new(0.0),
                abort_gen: AtomicU64::new(0),
            }),
        }
    }

    #[cfg(test)] // 生产路径经 shared.cfg.enabled 直读；此包装仅测试断言用
    pub fn enabled(&self) -> bool {
        self.shared.cfg.enabled
    }

    pub fn start(&self) -> Result<(), String> {
        self.shared.start(None)
    }

    /// P4 第二批: 语音编辑——录一段"改写指令"，LLM 按指令改写 `target`
    /// （上一段上屏全文）。校验不过直接报错（addon 侧不动原文）。
    pub fn start_edit(&self, target: &str) -> Result<(), String> {
        self.shared.start(Some(target))
    }

    pub fn stop(&self) -> Result<(), String> {
        self.shared.stop()
    }

    pub fn cancel(&self) {
        self.shared.cancel()
    }

    /// 编辑窗确认制：助手回传改后文本（2026-12-22）。
    pub fn confirm(&self, text: &str) -> Result<(), String> {
        self.shared.confirm(text)
    }

    /// addon 轮询；`focus` = 当前焦点程序名（Confirming 态更新页脚目标）。
    pub fn poll_with_target(&self, focus: Option<&str>) -> Status {
        self.shared.poll_with_target(focus)
    }

    /// 面板在线标志（A29）：voice_watch 订阅者非空（LINGXI_VOICE_PANEL 注
    /// 入可覆盖）。voice_start/stop 响应携带——addon 开录/转整理第一帧渲
    /// 染前即拿到，消掉等首拍 poll 的标志空窗（面板在线时文本框从第一帧
    /// 就零提示）。
    pub fn panel_online(&self) -> bool {
        let inner = self.shared.inner.lock().unwrap();
        self.shared
            .cfg
            .panel_override
            .unwrap_or(!inner.watchers.is_empty())
    }

    pub fn poll(&self) -> Status {
        self.shared.poll()
    }

    /// 注册语音事件推送流（voice_watch）。返回 (id, Receiver)；连接断开时调用
    /// unwatch(id) 注销。注册后立即补发一条当前状态快照，中途接入也能恢复面板。
    pub fn watch(&self) -> (usize, mpsc::Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let mut inner = self.shared.inner.lock().unwrap();
        let id = inner.watch_next_id;
        inner.watch_next_id += 1;
        let snapshot = json!({
            "type": "phase",
            "phase": inner.state.phase.as_str(),
            "partial": inner.state.partial,
            // 编辑模式标识（胶囊面板据此显示"改写"徽标；普通语音无此字段）
            "mode": if inner.state.edit_target.is_some() { "edit" } else { "normal" },
            // 最长录音时长，胶囊计时器显示 已讲/上限
            "max_ms": self.shared.cfg.max_record.as_millis() as u64,
            // Confirming 态的页脚目标（编辑窗助手消费；其余态为空）
            "target": inner.state.target,
        })
        .to_string();
        let _ = tx.send(snapshot);
        inner.watchers.push((id, tx));
        (id, rx)
    }

    pub fn unwatch(&self, id: usize) {
        let mut inner = self.shared.inner.lock().unwrap();
        inner.watchers.retain(|(wid, _)| *wid != id);
    }
}

impl Drop for VoiceEngine {
    fn drop(&mut self) {
        // 进程退出/引擎销毁时确保录音子进程不会遗留。
        self.shared.cancel();
    }
}

/// 写临时音频文件。unix 上收紧权限（0600，语音内容不出用户之外）；
/// windows 无对应模式语义，直接写。
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(bytes)
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, bytes)
    }
}

/// 启动录音进程：自定义命令（测试）> parec（PipeWire/Pulse）> arecord（ALSA）。
/// reader 线程把每块 PCM 追加到共享缓冲，并就地广播电平事件（悬浮面板波形）。
fn spawn_recorder(shared: &Arc<Shared>) -> Result<Recorder, String> {
    let cfg = &shared.cfg;
    let (program, args, label) = if let Some(custom) = &cfg.record_cmd {
        // 自定义命令按"一条字符串命令"执行：unix 走 sh -c；windows 走 cmd /C。
        #[cfg(unix)]
        {
            (
                std::path::PathBuf::from("/bin/sh"),
                vec!["-c".to_string(), custom.clone()],
                "自定义录音命令".to_string(),
            )
        }
        #[cfg(not(unix))]
        {
            (
                std::path::PathBuf::from("cmd"),
                vec!["/C".to_string(), custom.clone()],
                "自定义录音命令".to_string(),
            )
        }
    } else {
        spawn_default_recorder(cfg)?
    };
    // setsid（unix）: 让录音进程成为独立会话/进程组；停止时整组结束，避免
    // shell 孙进程继续持有 stdout 把 reader 卡死（实测踩坑）。windows 无进程
    // 组语义，直接启动（cmd /C 的孙进程随 cmd 退出，不持有 stdout 则自然终止）。
    #[cfg(unix)]
    let setsid = which("setsid");
    let mut cmd = {
        #[cfg(unix)]
        if let Some(ref setsid) = setsid {
            let mut c = Command::new(setsid);
            c.arg(&program).args(&args);
            c
        } else {
            let mut c = Command::new(&program);
            c.args(&args);
            c
        }
        #[cfg(not(unix))]
        {
            let mut c = Command::new(&program);
            if program == std::path::Path::new("cmd") && args.len() == 2 {
                // cmd /C <整条命令>：必须 raw_arg 免转义——Rust 对含引号参数
                // 的 \" 转义 cmd 不认，会把 \"C:\...\" 当文件名（实测踩坑）。
                use std::os::windows::process::CommandExt;
                c.raw_arg(&args[0]);
                c.raw_arg(&args[1]);
            } else {
                c.args(&args);
            }
            // CREATE_NO_WINDOW：录音器是控制台程序，server 本身无控制台
            // （pythonw spawn），不设会把黑框弹到前台
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x08000000);
            c
        }
    };
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("启动录音失败（{label}）: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("录音进程无 stdout")?;
    let pcm = Arc::new(Mutex::new(Vec::with_capacity(64 * 1024)));
    let pcm_cell = pcm.clone();
    let ev_shared = shared.clone();
    let pcm_cap = pcm_cap_bytes(cfg.max_record);
    let reader = thread::Builder::new()
        .name("lingxi-voice-rec".into())
        .spawn(move || {
            // 2048 字节 ≈ 64ms：电平事件粒度（面板端再叠加动画插值）。
            let mut buf = [0u8; 2048];
            let mut eof = false;
            loop {
                match stdout.read(&mut buf) {
                    Ok(0) => {
                        eof = true;
                        break;
                    }
                    Err(_) => break,
                    Ok(n) => {
                        {
                            let mut out = pcm_cell.lock().unwrap();
                            if out.len() < pcm_cap {
                                let take = n.min(pcm_cap - out.len());
                                out.extend_from_slice(&buf[..take]);
                            }
                            // 超过上限后继续读并丢弃，避免管道阻塞（watchdog 会停）
                        }
                        let rms = rms_of_pcm(&buf[..n]);
                        // A24 静音自动停：按块 RMS 更新开口/静音标记（看门狗
                        // 线程消费）。rms_of_pcm 为 0..=32767 原始尺度（广播
                        // 给面板端自行归一），silence_rms 为 0..1 归一阈值，
                        // 此处除以 32768.0 对齐量纲。此处只锁 vad 小锁，与
                        // pcm/inner 无嵌套。
                        vad_update(
                            &mut ev_shared.vad.lock().unwrap(),
                            rms / 32768.0,
                            ev_shared.cfg.silence_rms,
                            Instant::now(),
                            n as u64 * 1000 / (SAMPLE_RATE as u64 * 2),
                        );
                        // 电平随 voice_poll 下发（win 浮标音量条消费；
                        // watch 面板仍走下方 level 事件流，量纲各自维护）
                        *ev_shared.level.lock().unwrap() = rms / 32768.0;
                        ev_shared.broadcast(
                            &json!({"type":"level","rms":(rms * 100.0).round() / 100.0}).to_string(),
                        );
                    }
                }
            }
            // 录音器中途死亡（设备被拔/lingxi-rec 崩溃/驱动拒采错过早期
            // 100ms 探测窗）：EOF 时若会话仍在 Recording 就地 stop()，把
            // 已捕获的 PCM 走识别——否则会话挂在 Recording 上（VAD 无数据
            // 永不自动停），用户对空录到上限只能手动按停。stop 只起 worker
            // 不 join 本线程（finish/join 在 worker 里），此处调用无死锁。
            if eof {
                let live = {
                    let inner = ev_shared.inner.lock().unwrap();
                    inner.state.phase == Phase::Recording
                };
                if live {
                    eprintln!("lingxi-server: 录音进程提前退出（EOF），自动结束本会话");
                    let _ = ev_shared.stop();
                }
            }
        })
        .map_err(|e| format!("启动录音读取线程失败: {e}"))?;
    // 早期失败探测：100ms 内退出通常是没有音频服务/设备
    thread::sleep(Duration::from_millis(100));
    if let Ok(Some(status)) = child.try_wait() {
        let _ = reader.join();
        return Err(format!(
            "录音进程启动后立即退出（{label}，{status}）；请检查麦克风/音频服务"
        ));
    }
    #[cfg(unix)]
    let pgid = setsid.is_some().then(|| child.id() as i32);
    Ok(Recorder {
        child,
        pcm,
        reader: Some(reader),
        #[cfg(unix)]
        pgid,
        started: Instant::now(),
    })
}

/// 默认录音命令（unix）：parec（PipeWire/PulseAudio）> arecord（ALSA）。
#[cfg(unix)]
fn spawn_default_recorder(cfg: &Config) -> Result<(PathBuf, Vec<String>, String), String> {
    // 优先 parec（PipeWire/PulseAudio 环境）；可执行文件不存在再退回 arecord。
    if let Some(parec) = which("parec") {
        let mut args: Vec<String> = vec![
            "--format=s16le".into(),
            "--rate=16000".into(),
            "--channels=1".into(),
            "--raw".into(),
        ];
        if let Some(dev) = &cfg.record_device {
            args.push("-d".into());
            args.push(dev.clone());
        }
        return Ok((parec, args, "parec".to_string()));
    }
    if let Some(arecord) = which("arecord") {
        let mut args: Vec<String> = vec![
            "-q".into(), "-f".into(), "S16_LE".into(), "-r".into(), "16000".into(),
            "-c".into(), "1".into(), "-t".into(), "raw".into(),
        ];
        if let Some(dev) = &cfg.record_device {
            args.push("-D".into());
            args.push(dev.clone());
        }
        return Ok((arecord, args, "arecord".to_string()));
    }
    Err("未找到 parec/arecord，请先安装 PipeWire/PulseAudio 或 ALSA 工具".to_string())
}

/// 默认录音命令（windows）：WASAPI 采集尚未接入（W3 里程碑，对齐 whisper.cpp
/// Windows 版时一并实现）；显式 LINGXI_VOICE_RECORD_CMD 仍可用。
#[cfg(not(unix))]
fn spawn_default_recorder(_cfg: &Config) -> Result<(PathBuf, Vec<String>, String), String> {
    Err(
        "Windows 端默认录音（WASAPI）尚未接入；可设 LINGXI_VOICE_RECORD_CMD 指定\
         输出 16kHz/单声道/s16le 原始 PCM 到 stdout 的命令"
            .to_string(),
    )
}

#[cfg(unix)]
fn which(bin: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let p = dir.join(bin);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// 是否录到了非静音信号（阈值很低，只拒绝全零/近似全零的“哑麦”）。
fn has_signal(pcm: &[u8]) -> bool {
    pcm.chunks_exact(2).any(|c| {
        let v = i16::from_le_bytes([c[0], c[1]]);
        v.unsigned_abs() > 32
    })
}

/// 一块 PCM（s16le）的均方根，0..=32767 尺度；原始值直接广播，面板端做归一化。
fn rms_of_pcm(pcm: &[u8]) -> f32 {
    let mut sum = 0.0f64;
    let mut n = 0u64;
    for c in pcm.chunks_exact(2) {
        let v = i16::from_le_bytes([c[0], c[1]]) as f64;
        sum += v * v;
        n += 1;
    }
    if n == 0 {
        0.0
    } else {
        (sum / n as f64).sqrt() as f32
    }
}

/// 录音 PCM → WAV 字节（44 字节 RIFF 头 + 16bit 单声道 16kHz）。
pub fn pcm_to_wav(pcm: &[u8]) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32.wrapping_add(data_len)).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// ASR 文本清洗：去时间戳/空白行/特殊标记，中文之间不留空格。
pub fn clean_asr_text(raw: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        // whisper 的 [BLANK_AUDIO] / (音乐) 等标记
        if (t.starts_with('[') && t.ends_with(']')) || (t.starts_with('(') && t.ends_with(')')) {
            continue;
        }
        // 时间戳行（`-nt` 已关闭输出，这里防御旧版/异常输出）
        if t.contains("-->") {
            continue;
        }
        let lower = t.to_ascii_lowercase();
        if lower.contains("[blank_audio]") || t.contains("（音乐）") || t.contains("(音乐)") {
            continue;
        }
        parts.push(t.to_string());
    }
    let mut joined = String::new();
    for part in parts {
        if !joined.is_empty() {
            let prev = joined.chars().last().unwrap_or(' ');
            let next = part.chars().next().unwrap_or(' ');
            if prev.is_ascii_alphanumeric() && next.is_ascii_alphanumeric() {
                joined.push(' ');
            }
        }
        joined.push_str(&part);
    }
    normalize_cjk_spaces(&joined)
}

/// 去掉中文之间的空格；英文单词间的空格保留。
fn normalize_cjk_spaces(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        if c.is_whitespace() {
            let prev = if i > 0 { Some(chars[i - 1]) } else { None };
            let next = chars.get(i + 1).copied();
            let around_cjk = prev.map(is_cjk).unwrap_or(false) && next.map(is_cjk).unwrap_or(false);
            if around_cjk {
                continue;
            }
            // 连续空白折叠成一个
            if out.ends_with(' ') {
                continue;
            }
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF | 0x20000..=0x2A6DF)
}

fn has_cjk(s: &str) -> bool {
    s.chars().any(is_cjk)
}

/// 常见 whisper 静音幻觉：短录音里整句都是字幕腔直接丢弃。判定 = 幻觉短语
/// 覆盖率 ≥60%（归一去标点空白后）——旧整句子串匹配会误杀真实短语音
/// （1.5s 说"转发给张三"命中"转发"整段丢弃）；真话里幻觉词只占一小部分，
/// 纯幻觉输出几乎全由这些短语+标点拼成。
fn is_silence_hallucination(text: &str, duration_ms: u64) -> bool {
    if duration_ms > 2000 {
        return false;
    }
    const PAT: &[&str] = &[
        "谢谢观看",
        "谢谢大家",
        "字幕由",
        "请不吝点赞",
        "订阅",
        "转发",
        "打赏",
        "明镜与点点",
        "Amara.org",
        "字幕提供",
    ];
    const PUNCT: &str = "，。！？、；：…·,.!?;:()（）[]【】《》\"'“”‘’「」『』—-~";
    let norm: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && !PUNCT.contains(*c))
        .collect();
    if norm.is_empty() {
        return true;
    }
    let mut covered = 0usize;
    for p in PAT {
        if norm.contains(p) {
            covered += p.chars().count();
        }
    }
    covered * 5 >= norm.chars().count() * 3
}

/// worker 各阶段间的取消检查（generation 原子镜像）：会话已被 cancel/新
/// start 接管 → 中止剩余阶段。
fn gen_aborted(abort: &AtomicU64, gen: u64) -> bool {
    abort.load(Ordering::Relaxed) != gen
}

/// 裁掉尾部连续静音，保留 keep_ms 余量。静音自动停固定带 ~2s 尾静音，而
/// 「语音 + 长静音尾巴」恰是 whisper 字幕幻觉（"谢谢观看/请不吝点赞…"）
/// 的高发输入；裁尾防幻觉兼省转写时长。整段静音不动（end=0）——交给
/// has_signal/录音太短判定报错。threshold = 归一 RMS（与静音自动停同量纲）。
fn trim_tail_silence<'a>(pcm: &'a [u8], threshold: f32, keep_ms: u64) -> &'a [u8] {
    const BLOCK: usize = 2048; // 64ms @16k s16le
    let mut end = pcm.len();
    while end > 0 {
        // 头部残块（len 不是块整数倍）也参与检查，否则残留未检块导致
        // 全静音输入裁不干净、普通输入多裁一段
        let b = BLOCK.min(end);
        if rms_of_pcm(&pcm[end - b..end]) / 32768.0 >= threshold {
            break;
        }
        end -= b;
    }
    if end == 0 {
        return pcm;
    }
    let keep_bytes = (keep_ms * SAMPLE_RATE as u64 / 1000 * 2) as usize;
    &pcm[..(end + keep_bytes).min(pcm.len())]
}

fn process_pcm(
    cfg: &Config,
    pcm: &[u8],
    rec_ms: u64,
    generation: u64,
    abort: &AtomicU64,
    pinyin: Option<&(dyn Fn(&str) -> Option<String> + Send + Sync)>,
    postfix: Option<&crate::postfix::Checker>,
    edit_target: Option<&str>,
) -> Result<(String, String, bool), String> {
    if gen_aborted(abort, generation) {
        return Err("会话已取消".to_string());
    }
    // 尾静音裁剪在前：时长判定/ASR 分流/幻觉判定都按裁后口径
    let pcm = trim_tail_silence(pcm, cfg.silence_rms, 300);
    let samples = pcm.len() / 2;
    let audio_ms = samples as u64 * 1000 / SAMPLE_RATE as u64;
    if audio_ms < cfg.min_record.as_millis() as u64 {
        return Err(format!("录音太短（{:.1}s）", audio_ms as f64 / 1000.0));
    }
    if !has_signal(pcm) {
        return Err(
            "麦克风没有采集到声音（检查默认输入设备/静音，或设 LINGXI_VOICE_RECORD_DEVICE）"
                .to_string(),
        );
    }

    // WAV 全程内存直传（multipart 请求体本就在内存拼装）：临时 WAV 落盘只在
    // LINGXI_VOICE_KEEP_WAV=1（排障）时发生——进程被杀不再往 %TEMP% 残留
    // 音频（2026-11-05「音频即用即删」口径的崩溃面补全），partial 每 2.2s
    // 一次的落盘/删除开销也一并消失。
    let wav = pcm_to_wav(pcm);
    if cfg.keep_wav {
        let wav_path = std::env::temp_dir().join(format!(
            "lingxi-voice-{}-{}.wav",
            std::process::id(),
            generation
        ));
        let _ = write_private(&wav_path, &wav);
    }
    if gen_aborted(abort, generation) {
        return Err("会话已取消".to_string());
    }
    let asr_start = Instant::now();
    let raw = transcribe(cfg, &wav, audio_ms)?;
    let asr_ms = asr_start.elapsed().as_millis() as u64;
    if raw.trim().is_empty() || is_silence_hallucination(&raw, audio_ms) {
        return Err("没有识别到语音".to_string());
    }

    if let Some(target) = edit_target {
        // P4 第二批 语音编辑：ASR 出的"改写指令" + 原文走 LLM 改写。
        // 红线：改写失败**不回退原文**——返回 error，addon 不动原文。
        // 口述标点不适用（改写结果是 LLM 直出文本，规则映射反而可能破坏
        // 正文里 legitimately 出现的"逗号"等词）。
        let llm_start = Instant::now();
        if gen_aborted(abort, generation) {
            return Err("会话已取消".to_string());
        }
        let text = rewrite(cfg, &raw, target).map_err(|e| {
            eprintln!("lingxi-server: 语音改写失败，原文未动（{e}）");
            format!("语音改写失败：{e}（原文未动）")
        })?;
        // 语音文本不落盘（2026-11-05 主人定案）——日志只记时长与字数，
        // 不带文本内容（stderr 可能进 journald/文件）。
        eprintln!(
            "lingxi-server: 语音改写完成（录音 {:.1}s，ASR {}ms，LLM {}ms，{} 字）",
            rec_ms as f64 / 1000.0,
            asr_ms,
            llm_start.elapsed().as_millis() as u64,
            text.chars().count()
        );
        return Ok((text, raw, true));
    }

    let llm_start = Instant::now();
    if gen_aborted(abort, generation) {
        return Err("会话已取消".to_string());
    }
    let (final_text, used_llm) = cleanup(cfg, &raw, pinyin);
    // P4 口述标点：规则层映射（在 sanitize 之后做，不影响整理校验的长度口径）
    let final_text = if cfg.dict_punct {
        apply_dictation_punct(&final_text)
    } else {
        final_text
    };
    // N3 先检后纠门：词面覆盖率检（可疑才触发 LLM 纠错，接受条件全过才用；
    // None 返回 = 保留原文）。只在普通听写分支——改写分支以原文为锚且有
    // 失败即不动的语义，不走此门。
    let final_text = match postfix {
        Some(chk) => chk.fix(cfg, &final_text).unwrap_or(final_text),
        None => final_text,
    };
    let llm_ms = llm_start.elapsed().as_millis() as u64;
    // 同上：语音文本不落盘，日志只记时长与字数
    eprintln!(
        "lingxi-server: 语音完成（录音 {:.1}s，ASR {}ms，整理 {}ms{}，{} 字）",
        rec_ms as f64 / 1000.0,
        asr_ms,
        llm_ms,
        if used_llm { "" } else { "（回退原文）" },
        final_text.chars().count()
    );
    Ok((final_text, raw, used_llm))
}

/// 最终转写入口：≤60s 先打本地常驻 whisper-server，失败（或未配置本地
/// 服务）后走云端识别兜底链（transcribe_cloud）；>60s（录音上限已放宽到
/// 180s）直接走云端——本地 whisper 处理长音频慢且占推理窗口，平台 ASR
/// 无时长上限（唯一硬限 Base64≤10MB，录音封顶 230s 已在其内），且配更长
/// 超时。云端只在此处参与——流式增量（partial_loop →
/// transcribe_with_timeout）不碰云，防每 2.2s 一次的云端调用。
fn transcribe(cfg: &Config, wav: &[u8], audio_ms: u64) -> Result<String, String> {
    if audio_ms > CLOUD_ROUTE_MS {
        return transcribe_cloud(cfg, wav, cfg.asr_timeout.max(CLOUD_LONG_TIMEOUT));
    }
    // 「语音本地识别 = 0」（2026-12-22，input.conf 热读）：跳过本地 whisper
    // 直走云端识别链，不用停 whisper-server 进程（换机/省显存的开关接口）。
    if !crate::input_conf::voice_local_asr() {
        return transcribe_cloud(cfg, wav, cfg.asr_timeout);
    }
    match transcribe_with_timeout(cfg, wav, local_asr_timeout(cfg)) {
        Ok(t) => Ok(t),
        Err(e) => match transcribe_cloud(cfg, wav, cfg.asr_timeout) {
            Ok(t) => Ok(t),
            Err(ce) => Err(format!("{e}；云端兜底也失败: {ce}")),
        },
    }
}

/// 录音期间的流式转写循环：每新增 ≥interval 的音频就对累积 PCM 做一次增量
/// 识别（本线程串行 = 天然 in-flight 互斥）；失败静默保留上次文本。
/// 累积超过 30s 后不再流式（全量推理变慢，等最终结果）。
fn partial_loop(shared: Arc<Shared>, gen: u64, interval: Duration) {
    let min_new_bytes = interval.as_millis() as usize * (SAMPLE_RATE as usize * 2 / 1000);
    let min_total = SAMPLE_RATE as usize * 2 / 5; // <0.2s 没有转写意义
    let cap = SAMPLE_RATE as usize * 2 * 30;
    let mut last_len = 0usize;
    loop {
        thread::sleep(Duration::from_millis(200));
        let pcm_arc = {
            let inner = shared.inner.lock().unwrap();
            if inner.state.phase != Phase::Recording || inner.state.generation != gen {
                return; // 会话已结束/被新会话接管
            }
            match inner.recorder.as_ref() {
                Some(r) => r.pcm.clone(),
                None => return,
            }
        };
        // 锁内先判长再 clone：录满 30s 后每 200ms 全量拷贝 ~5.8MB 的无谓开销
        let snapshot = {
            let pcm = pcm_arc.lock().unwrap();
            let len = pcm.len();
            if len > cap
                || len < min_total
                || len.saturating_sub(last_len) < min_new_bytes
            {
                None
            } else {
                Some(pcm.clone())
            }
        };
        let Some(snapshot) = snapshot else { continue };
        last_len = snapshot.len();
        match transcribe_partial(&shared.cfg, &snapshot) {
            Ok(text) if !text.is_empty() => {
                let text = if shared.cfg.dict_punct {
                    apply_dictation_punct(&text)
                } else {
                    text
                };
                let line = json!({"type":"partial","text":text}).to_string();
                {
                    let mut inner = shared.inner.lock().unwrap();
                    if inner.state.phase != Phase::Recording || inner.state.generation != gen {
                        return;
                    }
                    inner.state.partial = text;
                }
                shared.broadcast(&line);
            }
            _ => {} // 流式失败静默：面板保留上次文本，最终结果不受影响
        }
    }
}

/// 对一段 PCM 快照做流式转写（供悬浮面板实时文字）。用较短超时避免抢占最终
/// 转写；尾静音裁剪+静音幻觉照常过滤。WAV 内存直传不落盘。
fn transcribe_partial(cfg: &Config, pcm: &[u8]) -> Result<String, String> {
    let pcm = trim_tail_silence(pcm, cfg.silence_rms, 300);
    let wav = pcm_to_wav(pcm);
    let text = transcribe_with_timeout(cfg, &wav, local_asr_timeout(cfg).min(Duration::from_secs(8)))?;
    let audio_ms = (pcm.len() / 2) as u64 * 1000 / SAMPLE_RATE as u64;
    if is_silence_hallucination(&text, audio_ms) {
        return Err("静音幻觉".to_string());
    }
    Ok(text)
}

fn transcribe_with_timeout(cfg: &Config, wav: &[u8], timeout: Duration) -> Result<String, String> {
    // P4 常驻 ASR：whisper-server 是唯一本地转写层。2026-11-15 主人拍板
    // whisper-cli 兜底层退役——服务不可达/超时/坏响应一律 Err，由 transcribe
    // 层交给云端识别兜底链，不再每次起 CLI 进程重载模型。
    // 端点每轮现读（asr_server_now）：conf「语音本地端点」> env 快照。
    match asr_server_now(cfg).as_deref() {
        Some(_) => transcribe_server(cfg, wav, timeout),
        None => Err("未配置本地 ASR 服务（LINGXI_VOICE_ASR_SERVER_URL）".to_string()),
    }
}

/// P4: whisper-server /inference（multipart form-data, file=<wav>）。
fn transcribe_server(cfg: &Config, wav: &[u8], timeout: Duration) -> Result<String, String> {
    let url = asr_server_now(cfg).ok_or("未配置 ASR 服务地址")?;
    let url = url.as_str();
    let ep = crate::http::parse_endpoint(url).map_err(|e| format!("ASR 服务地址非法: {e}"))?;
    const B: &str = "lingxi-voice-boundary-7f3a";
    let mut body = Vec::with_capacity(wav.len() + 256);
    body.extend_from_slice(
        format!(
            "--{B}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\n\
             Content-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{B}--\r\n").as_bytes());
    let resp = crate::http::post_bytes(
        &ep,
        "/inference",
        &format!("multipart/form-data; boundary={B}"),
        &body,
        timeout,
    )?;
    let v: serde_json::Value = serde_json::from_str(&resp).map_err(|_| "ASR 服务响应非 JSON".to_string())?;
    let text = v["text"]
        .as_str()
        .ok_or("ASR 服务响应缺 text 字段")?;
    let text = clean_asr_text(text);
    if text.is_empty() {
        return Err("没有识别到语音".to_string());
    }
    Ok(text)
}

/// 云端语音识别兜底（2026-11-05 主人定案：本地全挂才上云的备用选项）。
/// 链文件 = LINGXI_VOICE_ASR_CLOUD（默认 ~/.config/lingxi/cloud-asr.conf，
/// llm_chain.rs 同款节格式）。MiMo ASR 等 OpenAI 协议形态：chat/completions
/// + base64 WAV 音频（input_audio 内容块），响应取 choices[0].message.content。
/// 每次调用前现读文件；只最终转写调用，不进流式增量。
fn transcribe_cloud(cfg: &Config, wav: &[u8], default_timeout: Duration) -> Result<String, String> {
    let entries = crate::llm_chain::load_file(&cfg.asr_cloud_chain)
        .ok_or_else(|| "无云端 ASR 配置（cloud-asr.conf 缺失或无有效平台）".to_string())?;
    let b64 = base64_encode(wav);
    for p in &entries {
        let label = if p.name.is_empty() { &p.url } else { &p.name };
        let ep = match http::parse_endpoint(&p.url) {
            Ok(ep) => ep,
            Err(e) => {
                eprintln!("lingxi-server: 云端 ASR 平台 {label} 地址非法: {e}，换下一平台");
                continue;
            }
        };
        // 输出预算随音频时长走：230s 中文口述 ≈900+ 字，固定 1024 token 会把
        // 长音频转写截断在半句（截断稿还会被当正常结果上屏）
        let audio_s = (wav.len() / 2 / SAMPLE_RATE as usize) as u64;
        let max_tokens = (audio_s * 6 + 256).clamp(1024, 4096);
        let mut v = json!({
            "messages": [{"role": "user", "content": [{
                "type": "input_audio",
                "input_audio": {"data": format!("data:audio/wav;base64,{b64}")},
            }]}],
            "max_tokens": max_tokens,
        });
        if !p.model.is_empty() {
            v["model"] = Value::String(p.model.clone());
        }
        let key = (!p.api_key.is_empty()).then_some(p.api_key.as_str());
        let timeout = p.timeout.unwrap_or(default_timeout);
        match http::post_json_auth(&ep, "/v1/chat/completions", &v.to_string(), key, timeout) {
            Ok(resp) => {
                let content = serde_json::from_str::<serde_json::Value>(&resp)
                    .ok()
                    .and_then(|x| {
                        x["choices"][0]["message"]["content"]
                            .as_str()
                            .map(|s| s.to_string())
                    });
                match content.map(|c| clean_asr_text(&c)) {
                    Some(text) if !text.is_empty() => return Ok(text),
                    got => {
                        eprintln!(
                            "lingxi-server: 云端 ASR 平台 {label} 响应无有效文本，换下一平台",
                        );
                        drop(got);
                        continue;
                    }
                }
            }
            Err(e) => {
                eprintln!("lingxi-server: 云端 ASR 平台 {label} 失败: {e}，换下一平台");
                continue;
            }
        }
    }
    Err("云端 ASR 全部平台失败".to_string())
}

/// 手写 base64（std 无编码器；零新依赖红线）。标准字母表 + '=' 填充，
/// 供云端 ASR 的 input_audio 数据块用。
fn base64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// 运行子进程并限时；stdout/stderr 用线程读取，避免管道写满死锁。
/// 语音整理的 system 提示（pub 供 bench-llm 复用同一字面量，保证评测口径一致）。
pub const CLEANUP_SYSTEM_PROMPT: &str =
    "你是中文语音输入的文字整理助手。只输出整理后的最终文本，不要解释、不要编号、不要加引号或前缀。";

/// LLM 整理；任何失败回退 ASR 原文（返回 (最终文本, 是否用了 LLM)）。
fn cleanup(
    cfg: &Config,
    raw: &str,
    pinyin: Option<&(dyn Fn(&str) -> Option<String> + Send + Sync)>,
) -> (String, bool) {
    if cfg.llm_disabled {
        return (raw.to_string(), false);
    }
    // S2: 拼音引导——转写文本逐字读音（开关关/未接线/无 CJK 字 → None，
    // prompt 与旧版逐字节一致）。读音由词库字表反查，同音错字读音即真值。
    let readings = match (cfg.py_guide, pinyin) {
        (true, Some(f)) => f(raw),
        _ => None,
    };
    // 输出 token 上限随输入长度走，封顶放宽到 4096——512 会把长听写
    // （>224 字，如长段口述）的整理结果截断在句中（2026-12-09 复核 P1）。
    let max_tokens = (raw.chars().count() as u64 * 2 + 64).max(256).min(4096);
    // A23 深整链（2026-12-06 主人拍板）：命中深整条件先走深 prompt——
    // 守门不过（传输失败/长度比出界=疑似丢内容）回退轻整理，轻整理再走
    // 既有失败链回退 ASR 原文。守门即 sanitize_cleanup 的 1/4 长度下限
    // （去叹词的正常缩量 ~15-25%，缩过半说明模型在删事实内容）。
    if should_deep_organize(raw) {
        let messages_deep = json!([
            {"role": "system", "content": CLEANUP_SYSTEM_PROMPT},
            {"role": "user", "content": build_cleanup_prompt_deep(raw)}
        ]);
        if let Some(content) = llm_chat_chain(cfg, &messages_deep, max_tokens) {
            match sanitize_cleanup(&content, raw) {
                Some(t) => return (t, true),
                None => eprintln!("lingxi-server: 深整输出不合格 → 回退轻整理"),
            }
        } else {
            eprintln!("lingxi-server: 深整链失败 → 回退轻整理");
        }
    }
    let messages = json!([
        {"role": "system", "content": CLEANUP_SYSTEM_PROMPT},
        {"role": "user", "content": build_cleanup_prompt_pinyin(raw, &[], readings.as_deref())}
    ]);
    // 兜底链（llm_chain.rs）：多平台按序传输兜底，首个给出响应者胜出；
    // 全部失败回退 ASR 原文。model 字段由各平台条目自带。
    let content = match llm_chat_chain(cfg, &messages, max_tokens) {
        Some(c) => c,
        None => {
            eprintln!("lingxi-server: 语音整理全部平台失败，回退 ASR 原文");
            return (raw.to_string(), false);
        }
    };
    match sanitize_cleanup(&content, raw) {
        Some(t) => (t, true),
        None => {
            eprintln!("lingxi-server: 语音整理输出不合格，回退 ASR 原文");
            (raw.to_string(), false)
        }
    }
}

/// A23 深整条件：input.conf「语音整理深度」（自动=转写 ≥ 语音深整阈值字数；
/// 轻=永不；深=恒深）。未 init 进程（CLI/测试）走缺省=自动/40。
fn should_deep_organize(raw: &str) -> bool {
    match crate::input_conf::voice_organize_depth() {
        lingxi_core::engine::OrganizeDepth::Deep => true,
        lingxi_core::engine::OrganizeDepth::Light => false,
        lingxi_core::engine::OrganizeDepth::Auto => {
            raw.chars().count() >= crate::input_conf::voice_deep_min_chars() as usize
        }
    }
}

/// P4 口述标点（AI_PLAN §4，规则层不过 LLM）：最终文本里的口述词 → 标点/
/// 换行。一次扫描、长词优先（"感叹号"不会被"叹号"截胡——表里无重叠前缀，
/// 保守按 token 长度降序尝试）。LINGXI_VOICE_DICT_PUNCT=0 关闭。
pub fn apply_dictation_punct(text: &str) -> String {
    const MAP: &[(&str, &str)] = &[
        ("感叹号", "！"),
        ("问号", "？"),
        ("逗号", "，"),
        ("句号", "。"),
        ("顿号", "、"),
        ("冒号", "："),
        ("分号", "；"),
        ("换行", "\n"),
    ];
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    // 误伤守卫：正文里合法出现这些词不映射。换行的前后搭配最常见
    // （软换行/自动换行/强制换行/换行符/换行键）；问号/句号等裸词的歧义
    // 保留 11-02 定案原行为（说"问号"就是要在句尾出问号）
    const NEXT_GUARD: &[char] = &['符', '键'];
    const PREV_GUARD: &[char] = &['软', '动', '制'];
    'scan: while i < chars.len() {
        for (word, sym) in MAP {
            let w: Vec<char> = word.chars().collect();
            if i + w.len() <= chars.len() && chars[i..i + w.len()] == w[..] {
                let prev_ok = i == 0 || !PREV_GUARD.contains(&chars[i - 1]);
                let next_ok =
                    i + w.len() >= chars.len() || !NEXT_GUARD.contains(&chars[i + w.len()]);
                if prev_ok && next_ok {
                    out.push_str(sym);
                    i += w.len();
                    continue 'scan;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// A23 深整 prompt（2026-12-06）：长口述 → 正式书面版。轻整规则全继承，
/// 另加：感叹词/口头禅清零、口语转书面、按语义分段、内容保真红线
/// （sanitize_cleanup 1/4 长度下限为第二道守门）。pub 供 E2E/bench 断言
/// prompt 标记词。
pub fn build_cleanup_prompt_deep(raw: &str) -> String {
    format!(
        "把下面的口语转写整理成正式书面语，规则：\n\
         1. 删除全部感叹词和口头禅（嗯、啊、呃、那个、就是说、然后呢……），\
         语气词（吧、啦、呀、嘛）按书面语习惯酌情取舍，口语表达改为书面表达；\n\
         2. 说话人改口或自我纠正时只保留最终说法；\n\
         3. 同一个意思前后重复说了多遍（换个说法再说一遍也算重复）时，合并成一次表述，只保留最完整清楚的那次，其余重复全部删掉；\n\
         4. 内容较长时按语义分段；\n\
         5. 分点叙述（第一、第二、首先、然后……）整理成条目列表，行首加“1. 2. 3.”编号；\n\
         6. 严禁删减任何事实内容、严禁添加原文没有的信息——只改说法不改内容；\n\
         7. 补全标点，使用简体中文；中英文混说保留英文原文。\n\n{raw}"
    )
}

/// P2 完整版：非空 examples 在规则后附"用户惯用参考"段——只用于校正专有名词
/// 写法与风格，明令禁止把示例内容带进本次输出（sanitize_cleanup 仍兜底校验）；
/// 空 examples = 无参考段（bench-llm 基线口径）。
pub fn build_cleanup_prompt_full(raw: &str, examples: &[String]) -> String {
    build_cleanup_prompt_pinyin(raw, examples, None)
}

/// S2 拼音引导版: readings = 转写文本逐字读音标注（None 与旧版逐字节一致）。
/// 注音段插在规则/参考段之后、原文之前——最贴近待纠错文本。
pub fn build_cleanup_prompt_pinyin(
    raw: &str,
    examples: &[String],
    readings: Option<&str>,
) -> String {
    let mut s = format!(
        "整理下面的语音识别文本，规则：\n\
         1. 删除“嗯、呃、啊、那个、就是说、然后呢”等口头语；同一意思前后\
         重复说了多遍时（换个说法的复述也算）合并为一次表述，只保留最完整\
         清楚的一次，其余重复删掉；\
         “吧、啦、呀、嘛”等语气词酌情保留——多余时删，表达建议、商量等\
         语气时保留（问句句尾的“吗”始终保留，问句仍是问句）；\n\
         2. 说话人改口或自我纠正时，只保留最终说法（例如说了“不对，我是说明天”，\
只保留“明天”的意思，前面的弃用内容全部删掉）；\n\
         3. 口述的步骤或列表（第一、第二、首先、然后……）整理成每行一条，\
行首加“1. 2. 3.”编号；\n\
         4. 中英混说时保留英文单词和短语原文，不要翻译成中文；\n\
         5. 补全标点，使用简体中文；纠正明显的同音错别字；保持原意与全部\
         事实信息，不增删信息，不要扩写。"
    );
    if !examples.is_empty() {
        s.push_str("\n\n用户此前的语音输入（仅供校正专有名词写法与用词习惯，\
严禁把示例内容带入本次输出）：");
        for t in examples {
            s.push_str(&format!("\n- {t}"));
        }
    }
    if let Some(py) = readings {
        s.push_str("\n\n转写文本逐字读音（多音字以|分隔全部读音；仅用于结合上下文\
纠正同音错别字，读音与任何拼音不得出现在输出中）：\n");
        s.push_str(py);
    }
    s.push_str(&format!("\n\n{raw}"));
    s
}

/// P4 第二批 语音编辑：按指令改写原文。任何失败返回 Err（调用方让 addon
/// 保留原文），与普通语音整理的"回退原文"语义刻意不同——改写场景下回退
/// 等于什么都没发生，用户需要明确知道这次操作没生效。
fn rewrite(cfg: &Config, instruction: &str, target: &str) -> Result<String, String> {
    if cfg.llm_disabled {
        return Err("LLM 已关闭".to_string());
    }
    // N2: 口述指令先过动作词表（未命中 = 自由指令原路，行为与旧版一致）。
    let action = canonicalize_action(instruction);
    let instr = action.unwrap_or(instruction.trim());
    // 翻译动作的输出语言与原文不同：英文产出 token 量可显著超中文字数
    let is_translation = action.is_some_and(|a| a.contains("翻译成"));
    // 上限 4096 对齐 cleanup：目标段可达 1000 字（×2=2064 token），旧封顶
    // 1024 会把长段改写截断在半句（截断稿还能过 sanitize 上屏）
    let max_tokens = ((target.chars().count() as u64
        * if is_translation { 4 } else { 2 })
        + 64)
        .min(4096);
    let messages = json!([
        {"role": "system", "content": EDIT_SYSTEM_PROMPT},
        {"role": "user", "content": build_edit_prompt(instr, target)},
    ]);
    // 同 cleanup 的兜底链；全部平台传输失败 → Err（调用方让 addon 保留原文）
    let content = llm_chat_chain(cfg, &messages, max_tokens)
        .ok_or_else(|| "LLM 全部平台失败（改写未生效，原文保留）".to_string())?;
    sanitize_edit(&content, target, is_translation)
        .ok_or_else(|| "改写结果不合格".to_string())
}

/// P4 第二批 语音编辑改写 prompt：system 明令"只输出改写结果"，user 给
/// 原文 + 指令。不注入用户记忆 few-shot（改写以原文为锚，参考段反而干扰）。
pub const EDIT_SYSTEM_PROMPT: &str = "你是文本编辑助手。用户会给出一段原文和一个改写指令，\
你只输出改写后的文本：不要解释、不要任何前后缀、不要重复指令。";

/// N2（AI_RESEARCH T§4，A11 TalkLess 同构思想）: 语音编辑动作词表。
/// 高频口述动作 → 固定规范化指令串：小模型的自由发挥面越小越稳；语音侧
/// 不加 few-shot（2026-11-06 实证教训：同域示例会被通用小模型整段混进
/// 输出），词表本身就是稳定器。触发词按「包含」匹配、表序即优先序；
/// 未命中走自由指令原路，行为与旧版一致。
pub const EDIT_ACTIONS: &[(&[&str], &str)] = &[
    (
        &["更正式", "正式一点", "正式些", "正式一些", "书面一点", "书面化"],
        "把原文改写为更正式的书面语，保持原意与信息量，不要增删事实。",
    ),
    (
        &["更简短", "简短一点", "简洁一点", "更简洁", "精简", "缩短"],
        "把原文改写得更简短精炼，只保留核心信息，不要丢失关键事实。",
    ),
    (
        &["更口语", "口语一点", "口语化", "通俗一点"],
        "把原文改写为更口语自然的说法，像日常说话一样。",
    ),
    (
        &["列表", "分条", "列条目", "一条一条"],
        "把原文整理成条目式列表，每行一条，行首用数字编号，内容不增删。",
    ),
    (
        &["翻译成英文", "译成英文", "翻成英文", "翻译成英语", "译成英语"],
        "把原文完整翻译成英文，只输出英文译文。",
    ),
    (
        &["翻译成中文", "译成中文", "翻成中文", "翻译成简体中文"],
        "把原文完整翻译成简体中文，只输出中文译文。",
    ),
];

/// N2: 口述指令 → 规范化指令。命中返回 Some(规范指令)，未命中/否定式/
/// 空指令返回 None（走自由指令）。否定式（"不要太正式"）语义自由，若仍按
/// 词表匹配会被反向误伤（包含"正式"→更正式），显式排除。
pub fn canonicalize_action(instruction: &str) -> Option<&'static str> {
    let t = instruction.trim();
    if t.is_empty() {
        return None;
    }
    for neg in ["不要", "别太", "不用"] {
        if t.contains(neg) {
            return None;
        }
    }
    for (triggers, canon) in EDIT_ACTIONS {
        if triggers.iter().any(|tr| t.contains(tr)) {
            return Some(canon);
        }
    }
    None
}

pub fn build_edit_prompt(instruction: &str, target: &str) -> String {
    format!(
        "原文：\n{target}\n\n改写指令：{instruction}\n\n请按指令改写原文，只输出改写结果本身。"
    )
}

/// 清洗 LLM 输出的围栏/前缀/引号/空白（sanitize_cleanup 与 sanitize_edit 共用）。
pub(crate) fn strip_llm_noise(output: &str) -> String {
    let mut t = output.trim().to_string();
    // 围栏与前缀可能嵌套（"改写后：\n```…```"），循环清洗到不再变化为止。
    for _ in 0..3 {
        let before = t.clone();
        // 去 markdown 代码围栏
        if t.starts_with("```") {
            if let Some(nl) = t.find('\n') {
                t = t[nl + 1..].to_string();
                if let Some(end) = t.rfind("```") {
                    t.truncate(end);
                }
                t = t.trim().to_string();
            }
        }
        // 去常见前缀
        for p in [
            "整理后：",
            "整理结果：",
            "整理：",
            "输出：",
            "结果：",
            "语音识别结果：",
            "改写后：",
            "改写结果：",
            "改写：",
        ] {
            if let Some(rest) = t.strip_prefix(p) {
                t = rest.trim().to_string();
                break;
            }
        }
        if t == before {
            break;
        }
    }
    // 去外层引号：仅当首尾构成配对才剥（循环剥多层）。旧 trim_matches 逐字符
    // 剥不看配对，会把「“你好”是他说的」「《红楼梦》的作者」的首引号/书名号
    // 剥掉，留下悬空闭引号直接上屏
    const PAIRS: &[(char, char)] = &[
        ('"', '"'),
        ('\'', '\''),
        ('“', '”'),
        ('‘', '’'),
        ('「', '」'),
        ('『', '』'),
        ('《', '》'),
    ];
    let mut trimmed = t.trim().to_string();
    loop {
        let first = trimmed.chars().next();
        let last = trimmed.chars().last();
        let paired = match (first, last) {
            (Some(f), Some(l)) if f != l && trimmed.chars().count() >= 2 => {
                PAIRS.iter().any(|&(a, b)| a == f && b == l)
            }
            _ => false,
        };
        if !paired {
            break;
        }
        trimmed = trimmed
            .chars()
            .skip(1)
            .take(trimmed.chars().count() - 2)
            .collect();
    }
    // 列表化输出保留换行：按行清洗（normalize_cjk_spaces 会 trim，空行被滤掉）。
    trimmed
        .replace(['\r', '\t'], " ")
        .split('\n')
        .map(|line| normalize_cjk_spaces(line))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// 校验 LLM 整理结果；不合格返回 None（调用方回退原文）。
pub fn sanitize_cleanup(output: &str, raw: &str) -> Option<String> {
    let t = strip_llm_noise(output);
    if t.is_empty() {
        return None;
    }
    let raw_cjk = has_cjk(raw);
    if raw_cjk && !has_cjk(&t) {
        return None;
    }
    let raw_len = raw.chars().count().max(1);
    // 长度比例按去换行文本算；下限 1/4（自我纠正会自然删减掉改口前的内容）。
    let flat_len = t.chars().filter(|&c| c != '\n').count();
    if flat_len * 4 < raw_len || flat_len > raw_len * 2 + 30 {
        return None;
    }
    // 明显的“AI 拒绝/解释”输出
    for bad in ["抱歉", "无法完成", "作为 AI", "作为AI", "我不能", "以下是整理"] {
        if t.contains(bad) && !raw.contains(bad) {
            return None;
        }
    }
    Some(t)
}

/// 校验改写结果（P4 第二批）；不合格返回 None（调用方判改写失败）。
/// 与 sanitize_cleanup 的长度口径刻意不同：改写允许大幅缩短（"改短点"），
/// 不设下限比例，只设上界防失控生成；空串已在噪声清洗后过滤。
/// N2: cjk_free = 翻译动作（输出语言与原文不同是预期行为，跳过 CJK
/// 一致性检查；上界/AI 拒答检查照常生效）。
pub fn sanitize_edit(output: &str, target: &str, cjk_free: bool) -> Option<String> {
    let t = strip_llm_noise(output);
    if t.is_empty() {
        return None;
    }
    if !cjk_free && has_cjk(target) && !has_cjk(&t) {
        return None;
    }
    let target_len = target.chars().count().max(1);
    let flat_len = t.chars().filter(|&c| c != '\n').count();
    if flat_len > target_len * 3 + 30 {
        return None;
    }
    for bad in ["抱歉", "无法完成", "作为 AI", "作为AI", "我不能", "以下是改写"] {
        if t.contains(bad) && !target.contains(bad) {
            return None;
        }
    }
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A23 深整钉子（2026-12-06）：Auto 按字数阈值分档（未 init 进程走
    /// 缺省=自动/40）、深 prompt 带正式化与内容保真标记词、深整长度守门
    /// 复用 sanitize_cleanup 下限（缩过 1/4 判丢内容）。
    #[test]
    fn deep_organize_selection_prompt_and_guard() {
        assert!(!should_deep_organize("嗯那个去公园吧"), "短口语走轻整理");
        let long_utterance = "那个我就是说我们明天啊一起去公园，然后呢讨论一下新功能的第一点第二点和第三点，还有那个时间安排的问题".to_string();
        assert!(should_deep_organize(&long_utterance), "长口述走深整理");
        let p = build_cleanup_prompt_deep(&long_utterance);
        assert!(p.contains("正式书面语"), "深 prompt 带正式化指令");
        assert!(p.contains("严禁删减任何事实内容"), "内容保真红线在 prompt");
        assert!(p.contains(&long_utterance), "原文在 prompt 尾部");
        // 轻整（短口语路径）强制去口头禅；语气词酌情保留（2026-12-06 主人
        // 定案：必删太硬，建议/商量语气靠它表达——问句「吗」恒保留）
        let light = build_cleanup_prompt_full("嗯那个明天去公园吧", &[]);
        assert!(light.contains("等口头语"), "轻整去口头禅: {light}");
        assert!(light.contains("合并为一次表述"), "轻整去重: {light}");
        assert!(light.contains("酌情保留"), "语气词酌情: {light}");
        assert!(light.contains("问句句尾的“吗”始终保留"), "问句保护在列: {light}");
        let deep = build_cleanup_prompt_deep("x");
        assert!(deep.contains("酌情取舍"), "深整语气词按书面语习惯酌情: {deep}");
        // 12-24 主人拍板：口语前后重复（含换个说法的复述）须合并去重，
        // 深整/轻整两路 prompt 都钉标记词。
        assert!(deep.contains("合并成一次表述"), "深整去重指令: {deep}");
        assert!(light.contains("合并为一次表述"), "轻整去重指令: {light}");
        // 守门：深整输出缩到原文 1/4 以下 = 疑似丢内容 → 拒用（回退轻整理）
        assert!(sanitize_cleanup("好", &long_utterance).is_none());
        let formal = "我们明天一起去公园，讨论新功能的三点与时间安排。";
        assert!(sanitize_cleanup(formal, &long_utterance).is_some(), "正常缩量放行");
    }

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "lingxi-voice-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// 写可执行测试脚本（unix：shell + python3）；windows 引擎级录音测试
    /// 不跑（见各 #[cfg(unix)] 测试），此助手不编译。
    #[cfg(unix)]
    fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    fn fake_llm(response: &str) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let n = Arc::new(AtomicUsize::new(0));
        let count = n.clone();
        let body = response.to_string();
        thread::spawn(move || {
            for s in listener.incoming() {
                let Ok(mut s) = s else { break };
                count.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 8192];
                let _ = s.read(&mut buf);
                let payload = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(payload.as_bytes());
            }
        });
        (url, n)
    }

    fn test_cfg(_dir: &Path, llm_url: &str) -> Config {
        Config {
            enabled: true,
            disabled_reason: None,
            asr_timeout: Duration::from_secs(5),
            record_device: None,
            record_cmd: None,
            max_record: Duration::from_secs(5),
            min_record: Duration::from_millis(100),
            llm_url: llm_url.to_string(),
            llm_api_key: String::new(),
            llm_model: String::new(),
            chain_path: std::env::temp_dir().join(format!(
                "lingxi-voice-test-no-chain-{}.conf",
                std::process::id()
            )),
            asr_cloud_chain: std::env::temp_dir().join(format!(
                "lingxi-voice-test-no-asr-cloud-{}.conf",
                std::process::id()
            )),
            llm_timeout: Duration::from_secs(2),
            llm_disabled: false,
            keep_wav: false,
            partial_ms: 0,
            py_guide: false, // 默认关(4B 实测否决,2026-11-05)
            asr_server: None,
            dict_punct: true,
            silence_stop_ms: None, // 测试缺省关（纯逻辑用例单独覆盖 vad_*）
            silence_rms: 0.012,
            editor_commit: false, // 测试缺省直投（编辑窗用例显式开）
            ready_expiry_secs: 1, // 限期自愈用例 1s 到期
            panel_override: None, // 测试缺省按订阅者推导（面板用例单独注入）
        }
    }

    #[test]
    fn silent_pcm_is_rejected() {
        assert!(!has_signal(&vec![0u8; 32_000]));
        assert!(has_signal(&[0u8, 16, 0, 0]));
        assert!(has_signal(&[0xff, 0x7f]));
    }

    #[test]
    fn wav_header_is_valid() {
        let pcm = vec![0u8; 32_000];
        let wav = pcm_to_wav(&pcm);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), SAMPLE_RATE);
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 32_000);
        assert_eq!(wav.len(), 44 + 32_000);
    }

    #[test]
    fn asr_text_cleaning() {
        assert_eq!(clean_asr_text("你好 世界\n[BLANK_AUDIO]"), "你好世界");
        assert_eq!(clean_asr_text("我 想 去 公园"), "我想去公园");
        assert_eq!(clean_asr_text("用 Python 写 代码"), "用 Python 写代码");
        assert_eq!(clean_asr_text("\n\n[BLANK_AUDIO]\n"), "");
        assert_eq!(clean_asr_text("(音乐)\n谢谢"), "谢谢");
        // 时间戳（whisper -nt 已关，但防御旧输出）
        assert_eq!(clean_asr_text("00:00:01,000 --> 00:00:02,000\n你好"), "你好");
    }

    #[test]
    fn hallucination_guard_only_short() {
        assert!(is_silence_hallucination("谢谢观看。", 900));
        assert!(!is_silence_hallucination("谢谢观看", 5000));
        // 覆盖率判定：真实语音里幻觉词只占一小部分，不再整句子串误杀
        assert!(!is_silence_hallucination("转发给张三", 1500));
        assert!(is_silence_hallucination(
            "请不吝点赞订阅转发打赏支持明镜与点点栏目",
            1800
        ));
        assert!(is_silence_hallucination("，。！", 900), "纯标点=静音幻觉");
    }

    #[test]
    fn cleanup_sanitize() {
        let raw = "对我做了介绍啊那么我想说的是呢大家如果对我的研究感兴趣呢";
        assert_eq!(
            sanitize_cleanup("“对我做了介绍。那么我想说的是，大家如果对我的研究感兴趣呢。”", raw).unwrap(),
            "对我做了介绍。那么我想说的是，大家如果对我的研究感兴趣呢。"
        );
        assert_eq!(sanitize_cleanup("整理后：你好。", "你好啊").unwrap(), "你好。");
        assert!(sanitize_cleanup("抱歉，我无法完成。", raw).is_none());
        assert!(sanitize_cleanup("", raw).is_none());
        assert!(sanitize_cleanup("ok", raw).is_none(), "中文输入不允许纯英文输出");
    }

    /// 去外层引号只剥成对引号（2026-12-21 审查修复）：引文/书名起头或结尾的
    /// 合法正文不再被剥出悬空闭引号
    #[test]
    fn strip_quotes_only_paired() {
        assert_eq!(
            sanitize_cleanup("“你好”是他说的", "你好是他说的").unwrap(),
            "“你好”是他说的"
        );
        assert_eq!(sanitize_cleanup("他说“明天”", "他说明天").unwrap(), "他说“明天”");
        assert_eq!(
            sanitize_cleanup("《红楼梦》的作者", "红楼梦的作者").unwrap(),
            "《红楼梦》的作者"
        );
        // 成对包裹（LLM 加引号的常见形态）照旧剥
        assert_eq!(sanitize_cleanup("“你好”", "你好").unwrap(), "你好");
        assert_eq!(sanitize_cleanup("““你好””", "你好").unwrap(), "你好");
    }

    #[test]
    fn prompt_contains_raw_and_rules() {
        let p = build_cleanup_prompt_full("测试文本", &[]);
        assert!(p.contains("测试文本"));
        assert!(p.contains("标点"));
        assert!(p.contains("同音"));
        // V1.2 整理规则（Typeless 参考）：自我纠正/列表结构化/中英混合。
        assert!(p.contains("自我纠正"));
        assert!(p.contains("列表"));
        assert!(p.contains("英文"));
    }

    // ---- P2: few-shot 参考段（bench-llm 基准注入用） ----

    /// 空 examples = 无参考段；非空时带"用户此前的语音输入"参考段。
    #[test]
    fn cleanup_prompt_with_and_without_examples() {
        let empty = build_cleanup_prompt_full("测试文本", &[]);
        assert!(!empty.contains("用户此前的语音输入"), "{empty}");
        let p = build_cleanup_prompt_full("测试文本", &["我们聊聊灵犀输入法吧".to_string()]);
        assert!(p.contains("用户此前的语音输入"), "{p}");
        assert!(p.contains("- 我们聊聊灵犀输入法吧"), "{p}");
        assert!(p.contains("严禁把示例内容带入本次输出"), "{p}");
        assert!(p.ends_with("测试文本"));
    }

    /// 记录请求体的假 LLM（单应答；按 Content-Length 读齐再回包，head/body
    /// 分段到达时单次 read 会截断请求体）。A1 断言测试也要用，跨平台不门控。
    fn fake_llm_cap(response: &str) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let bodies = Arc::new(std::sync::Mutex::new(Vec::new()));
        let b2 = bodies.clone();
        let body = response.to_string();
        thread::spawn(move || {
            for s in listener.incoming() {
                let Ok(mut s) = s else { break };
                let mut buf = Vec::new();
                let mut tmp = [0u8; 8192];
                let mut clen = 0usize;
                let mut start = 0usize;
                loop {
                    let n = s.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if clen == 0 {
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            let headers = String::from_utf8_lossy(&buf[..pos]).into_owned();
                            clen = headers
                                .lines()
                                .find_map(|l| {
                                    let (k, v) = l.split_once(':')?;
                                    if k.eq_ignore_ascii_case("content-length") {
                                        v.trim().parse::<usize>().ok()
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or(0);
                            start = pos + 4;
                        }
                    }
                    if clen > 0 && buf.len() >= start + clen {
                        break;
                    }
                }
                if clen > 0 {
                    b2.lock().unwrap()
                        .push(String::from_utf8_lossy(&buf[start..start + clen]).into_owned());
                }
                let payload = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(payload.as_bytes());
            }
        });
        (url, bodies)
    }

    // ---- P4: 口述标点（规则层）----

    #[test]
    fn dictation_punct_mapping() {
        assert_eq!(
            apply_dictation_punct("今天开会逗号讨论新功能句号"),
            "今天开会，讨论新功能。"
        );
        assert_eq!(apply_dictation_punct("第一点打开设置换行第二点点网络"), "第一点打开设置\n第二点点网络");
        assert_eq!(apply_dictation_punct("真的吗问号太好了感叹号"), "真的吗？太好了！");
        assert_eq!(apply_dictation_punct("比如如下冒号一逗号二分号三"), "比如如下：一，二；三");
        // 无口述词原样返回
        assert_eq!(apply_dictation_punct("普通文本保持不变。"), "普通文本保持不变。");
        // 误伤守卫（2026-12-21 审查修复）：换行符/软换行 等正文词不映射
        assert_eq!(apply_dictation_punct("每行末尾加换行符"), "每行末尾加换行符");
        assert_eq!(apply_dictation_punct("打开软换行设置"), "打开软换行设置");
        assert_eq!(apply_dictation_punct("支持自动换行吗"), "支持自动换行吗");
        // 长词优先: 感叹号 不被 问号 表内前缀截断（无此情形，钉住行为）
        assert_eq!(apply_dictation_punct("感叹号问号"), "！？");
        // 空串安全
        assert_eq!(apply_dictation_punct(""), "");
    }

    /// 开关关闭: process_pcm 出口不做映射（直接测函数级开关语义在 process_pcm,
    /// 这里钉 cfg.dict_punct=false 时 partial/final 均不映射——函数本身无开关,
    /// 开关在调用点;故钉 Config 字段存在性即可,行为由上面测试覆盖）。
    #[test]
    fn dictation_punct_config_field_exists() {
        let cfg = test_cfg(Path::new("/tmp"), "http://127.0.0.1:1");
        assert!(cfg.dict_punct, "默认开");
        let mut cfg2 = test_cfg(Path::new("/tmp"), "http://127.0.0.1:1");
        cfg2.dict_punct = false;
        assert!(!cfg2.dict_punct);
    }

    // ---- P4: 常驻 ASR（whisper-server 唯一本地层，2026-11-15 CLI 兜底退役）----

    /// 假 whisper-server: 收 multipart → 回 {"text": ...}。
    fn fake_asr_server(
        text: &'static str,
        capture: Arc<std::sync::Mutex<Vec<String>>>,
        delay: Duration,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            for s in listener.incoming() {
                let Ok(mut s) = s else { break };
                let mut buf = Vec::new();
                let mut tmp = [0u8; 16384];
                let mut clen = 0usize;
                let mut start = 0usize;
                loop {
                    let n = s.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if clen == 0 {
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            let headers = String::from_utf8_lossy(&buf[..pos]).into_owned();
                            clen = headers
                                .lines()
                                .find_map(|l| {
                                    let (k, v) = l.split_once(':')?;
                                    if k.eq_ignore_ascii_case("content-length") {
                                        v.trim().parse::<usize>().ok()
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or(0);
                            start = pos + 4;
                        }
                    }
                    if clen > 0 && buf.len() >= start + clen {
                        break;
                    }
                }
                let headers = String::from_utf8_lossy(&buf[..start.saturating_sub(4)]).into_owned();
                capture.lock().unwrap().push(headers);
                if !delay.is_zero() {
                    thread::sleep(delay);
                }
                let body = format!("{{\"text\":\"{}\"}}", text);
                let payload = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(payload.as_bytes());
            }
        });
        url
    }

    /// server 路径: multipart 请求头正确、text 解析回传；坏响应回 Err。
    #[test]
    fn transcribe_server_roundtrip_and_garbage() {
        let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
        let url = fake_asr_server("嗯那个我们明天去公园吧", captured.clone(), Duration::ZERO);
        let dir = tmp_dir("asrsrv");
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.asr_server = Some(url);
        let t = transcribe_server(&cfg, b"RIFFxxxxWAVEfmt", Duration::from_secs(2)).unwrap();
        assert_eq!(t, "嗯那个我们明天去公园吧");
        let hs = captured.lock().unwrap();
        assert_eq!(hs.len(), 1);
        assert!(hs[0].contains("POST /inference"), "{}", hs[0]);
        assert!(hs[0].contains("multipart/form-data; boundary=lingxi-voice-boundary-7f3a"), "{}", hs[0]);
        // 垃圾响应 → Err
        let url2 = fake_asr_server("", Arc::new(std::sync::Mutex::new(Vec::new())), Duration::ZERO);
        // 空文本: {"text":""} → clean_asr_text 空 → Err
        let mut cfg2 = test_cfg(&dir, "http://127.0.0.1:1");
        cfg2.asr_server = Some(url2);
        assert!(transcribe_server(&cfg2, b"RIFFxxxxWAVEfmt", Duration::from_secs(2)).is_err());
    }

    /// 2026-11-15 CLI 兜底层退役：server 不可达 → with_timeout 层直接 Err
    /// （不再每次起 CLI 进程重载模型），由 transcribe 层交云端兜底链处理。
    #[test]
    fn transcribe_server_dead_errors_without_cli_fallback() {
        let dir = tmp_dir("asrfallback");
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.asr_server = Some("http://127.0.0.1:1".to_string()); // 死端口
        cfg.asr_timeout = Duration::from_secs(3);
        let err = transcribe_with_timeout(&cfg, b"RIFFxxxxWAVEfmt", cfg.asr_timeout)
            .expect_err("server 死亡必须 Err，不再回退 CLI");
        assert!(!err.contains("云端"), "with_timeout 层不碰云端: {err}");
    }

    /// 12-24 语音页本地端点对齐轮：端点取值 conf > 非 conf 快照；空白视同
    /// 未配置；trim。
    #[test]
    fn asr_server_pick_prefers_conf_over_static() {
        assert_eq!(
            pick_asr_server(Some("http://a".into()), Some("http://b".into())).as_deref(),
            Some("http://a"),
            "conf 热值压过静态快照"
        );
        assert_eq!(
            pick_asr_server(Some("  ".into()), Some("http://b".into())).as_deref(),
            Some("http://b"),
            "conf 空白 → 回落快照"
        );
        assert_eq!(
            pick_asr_server(None, Some("http://b".into())).as_deref(),
            Some("http://b")
        );
        assert_eq!(pick_asr_server(None, None), None, "两侧都无 = 未配置");
        assert_eq!(pick_asr_server(None, Some(" ".into())), None, "快照空白视同未配置");
        assert_eq!(
            pick_asr_server(Some(" http://a ".into()), None).as_deref(),
            Some("http://a"),
            "取值 trim"
        );
    }

    /// 12-24 对齐轮：conf「语音本地超时毫秒」压过 env/缺省档位——慢 ASR 被
    /// 本地超时掐断；0/缺省回落原档位。
    #[test]
    fn local_asr_timeout_conf_cuts_slow_asr() {
        let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
        let url = fake_asr_server("嗯那个我们明天去公园吧", captured.clone(), Duration::from_secs(2));
        let dir = tmp_dir("asrtimeout");
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.asr_server = Some(url);
        cfg.asr_timeout = Duration::from_secs(5);
        // 纯函数三态：conf>0 生效、0/None 回落
        assert_eq!(pick_local_asr_timeout(Some(800), cfg.asr_timeout), Duration::from_millis(800));
        assert_eq!(pick_local_asr_timeout(Some(0), cfg.asr_timeout), cfg.asr_timeout);
        assert_eq!(pick_local_asr_timeout(None, cfg.asr_timeout), cfg.asr_timeout);
        // conf 300ms：慢 ASR（2s 才答）被本地超时掐断 → 秒 Err
        let t0 = std::time::Instant::now();
        assert!(transcribe_server(&cfg, b"RIFFxxxxWAVEfmt",
                                  pick_local_asr_timeout(Some(300), cfg.asr_timeout))
            .is_err(), "慢 ASR 应被 conf 300ms 档掐断");
        assert!(t0.elapsed() < Duration::from_millis(1500), "300ms 超时应秒拒，实际 {:?}", t0.elapsed());
        // 无 conf 档 → env/缺省档位（5s），慢 ASR 正常返回
        let t = transcribe_server(&cfg, b"RIFFxxxxWAVEfmt",
                                  pick_local_asr_timeout(None, cfg.asr_timeout)).unwrap();
        assert_eq!(t, "嗯那个我们明天去公园吧");
    }

    /// 按时长分流（2026-11-05）：录音超 60s 最终转写直走云端（跳过本地层，
    /// 平台无显式时长上限、唯一硬限 Base64≤10MB，录音封顶 230s 在其内），
    /// 60s 以内本地 server 优先、云端仅兜底（2026-11-15 CLI 兜底退役后，
    /// server 失败即落云端）。假云端返回与本地不同的文本，指认走了哪条路。
    #[test]
    #[cfg(unix)]
    fn transcribe_routes_long_audio_straight_to_cloud() {
        let dir = tmp_dir("asrroute");
        let (cloud_url, hits) =
            fake_llm(r#"{"choices":[{"message":{"content":"云端文本"}}]}"#);
        let chain = dir.join("cloud-asr.conf");
        std::fs::write(
            &chain,
            format!(
                "[假云端]\n地址 = {cloud_url}/v1/chat/completions\n模型 = fake-asr\n超时 = 5000\n"
            ),
        )
        .unwrap();
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.asr_server = Some("http://127.0.0.1:1".to_string()); // 本地 server 死端口
        cfg.asr_cloud_chain = chain;

        // >60s：直走云端（本地 server 不被调用）
        let t = transcribe(&cfg, b"RIFFxxxxWAVEfmt", 61_000).unwrap();
        assert_eq!(t, "云端文本", "长音频应直走云端，跳过本地层");
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // ≤60s：先打本地 server（此处死端口）→ 失败后云端兜底
        let t2 = transcribe(&cfg, b"RIFFxxxxWAVEfmt", 59_999).unwrap();
        assert_eq!(t2, "云端文本", "server 失败后短音频应落云端兜底");
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    /// 2026-11-15 CLI 兜底层退役：未配置本地 ASR 服务时，短音频也直接走云端
    /// 兜底链；with_timeout 层（流式增量）则直接 Err 且不碰云。
    #[test]
    fn transcribe_without_local_server_goes_straight_to_cloud() {
        let dir = tmp_dir("asrnolocal");
        let (cloud_url, hits) =
            fake_llm(r#"{"choices":[{"message":{"content":"云端文本"}}]}"#);
        let chain = dir.join("cloud-asr.conf");
        std::fs::write(
            &chain,
            format!(
                "[假云端]\n地址 = {cloud_url}/v1/chat/completions\n模型 = fake-asr\n超时 = 5000\n"
            ),
        )
        .unwrap();
        let cfg = test_cfg(&dir, "http://127.0.0.1:1");
        assert!(cfg.asr_server.is_none());

        let mut cfg_cloud = cfg.clone();
        cfg_cloud.asr_cloud_chain = chain;
        let t = transcribe(&cfg_cloud, b"RIFFxxxxWAVEfmt", 59_999).unwrap();
        assert_eq!(t, "云端文本", "无本地服务时短音频应直接走云端");
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // with_timeout 层：无本地服务直接 Err，云端不被调用（流式不碰云）
        assert!(transcribe_with_timeout(&cfg, b"RIFFxxxxWAVEfmt", Duration::from_secs(1)).is_err());
        assert_eq!(hits.load(Ordering::SeqCst), 1, "流式层不碰云端");
    }

    /// 空 content 按传输失败换下一平台（2026-12-21 审查修复）：思考模型漏关
    /// 思考/端点配错的典型形态是回 200 但 content 空——此前直接当模型质量
    /// 问题回退原文，后面配置正确的平台没机会出场。
    #[test]
    fn llm_empty_content_moves_to_next_platform() {
        let dir = tmp_dir("emptychain");
        let (url1, h1) = fake_llm(r#"{"choices":[{"message":{"content":""}}]}"#);
        let (url2, h2) = fake_llm(r#"{"choices":[{"message":{"content":"整理好的文本。"}}]}"#);
        let chain = dir.join("chain.conf");
        std::fs::write(
            &chain,
            format!(
                "[甲]\n地址 = {url1}/v1/chat/completions\n\n[乙]\n地址 = {url2}/v1/chat/completions\n"
            ),
        )
        .unwrap();
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.chain_path = chain;
        let (text, used) = cleanup(&cfg, "明天去公园吧", None);
        assert_eq!(text, "整理好的文本。");
        assert!(used);
        assert_eq!(h1.load(Ordering::SeqCst), 1, "空 content 平台被跳过");
        assert_eq!(h2.load(Ordering::SeqCst), 1, "下一平台接手");
    }

    /// S2 拼音引导（默认关，2026-11-05 4B 实测否决，=1 显式开）:
    /// 注音段进 prompt;None/默认关与旧版逐字节一致;
    /// 请求体开关语义（fake LLM 抓包）。
    #[test]
    fn cleanup_prompt_pinyin_guidance() {
        let raw = "我想明天去公源";
        // 与旧版逐字节一致（bench-llm 基线口径不漂移）
        assert_eq!(
            build_cleanup_prompt_pinyin(raw, &[], None),
            build_cleanup_prompt_full(raw, &[]),
            "readings=None 必须与旧版逐字节一致"
        );
        // 带注音: 注音段在原文之前，含逐字读音
        let p = build_cleanup_prompt_pinyin(raw, &[], Some("我 wo 想 xiang 公 gong 源 yuan"));
        assert!(p.contains("转写文本逐字读音"));
        assert!(p.contains("公 gong 源 yuan"));
        assert!(p.rfind("我想明天去公源").unwrap() > p.rfind("公 gong").unwrap(),
            "注音段须在原文之前");
        // 开关在请求体层面生效：py_guide=0 时不注音（即使注音器在场）
        let dir = tmp_dir("s2-py-guide");
        let (url, bodies) =
            fake_llm_cap(r#"{"choices":[{"message":{"content":"我想明天去公园"}}]}"#);
        let cfg = test_cfg(&dir, &url);
        let ann = |t: &str| Some(format!("{t} 读音"));
        let _t = cleanup(&cfg, raw, Some(&ann));
        let last = bodies.lock().unwrap().last().unwrap().clone();
        assert!(!last.contains("逐字读音"), "默认关: 请求体无注音段: {last}");
        let cfg_on = Config { py_guide: true, ..test_cfg(&dir, &url) };
        let _t = cleanup(&cfg_on, raw, Some(&ann));
        assert!(bodies.lock().unwrap().last().unwrap().contains("逐字读音"),
            "=1 显式开: 请求体含注音段");
    }

    /// A1（FEATURES 待吸收思想，win 侧 W3 实证）：整理与改写两条 LLM 路径的
    /// 请求体都必须钉死 enable_thinking=false（理由见 enhance 同名测试）。
    #[test]
    fn llm_requests_pin_thinking_off() {
        let dir = tmp_dir("think-pin");
        let raw = "嗯那个我们明天去公园吧";
        // cleanup（语音整理）
        let (url, bodies) =
            fake_llm_cap(r#"{"choices":[{"message":{"content":"我们明天去公园吧。"}}]}"#);
        let cfg = test_cfg(&dir, &url);
        let (_t, used) = cleanup(&cfg, raw, None);
        assert!(used);
        // rewrite（F9 语音编辑）
        let (url2, bodies2) =
            fake_llm_cap(r#"{"choices":[{"message":{"content":"我们昨天去了公园。"}}]}"#);
        let cfg2 = test_cfg(&dir, &url2);
        rewrite(&cfg2, "把明天改成昨天", raw).unwrap();
        for (path, bs) in [("cleanup", bodies), ("rewrite", bodies2)] {
            let b = bs.lock().unwrap();
            assert!(!b.is_empty(), "{} 应发出请求", path);
            for req in b.iter() {
                let v: serde_json::Value = serde_json::from_str(req).unwrap();
                assert_eq!(
                    v["chat_template_kwargs"]["enable_thinking"],
                    serde_json::Value::Bool(false),
                    "{} 请求体必须显式关思考: {}",
                    path,
                    req
                );
            }
        }
    }

    /// 假录音脚本 + 假常驻 ASR server 的引擎级公共驱动（unix only：进程组语义）。
    #[cfg(unix)]
    fn run_engine_case(rec_body: &str, asr_text: &'static str, llm_content: &str) -> (Status, Arc<AtomicUsize>) {
        let dir = tmp_dir("e2e");
        let rec = write_script(&dir, "rec.sh", rec_body);
        let (url, count) = fake_llm(&format!(
            r#"{{"choices":[{{"message":{{"content":"{}"}}}}]}}"#,
            llm_content
        ));
        let mut cfg = test_cfg(&dir, &url);
        cfg.record_cmd = Some(rec.to_string_lossy().into_owned());
        cfg.asr_server = Some(fake_asr_server(
            asr_text,
            Arc::new(std::sync::Mutex::new(Vec::new())),
            Duration::ZERO,
        ));
        let eng = VoiceEngine::new(cfg);
        eng.start().unwrap();
        thread::sleep(Duration::from_millis(150));
        eng.stop().unwrap();
        let mut last = Status::default();
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(50));
            last = eng.poll();
            if last.state == "ready" || last.state == "error" {
                break;
            }
        }
        (last, count)
    }

    #[test]
    #[cfg(unix)]
    fn full_pipeline_with_fake_recorder_asr_llm() {
        // 录音脚本输出 0.5s 静音后挂起；stop 时被 kill，reader 已拿到 PCM。
        let rec = "python3 -c 'import sys,time;sys.stdout.buffer.write(b\"\\x00\\x10\"*8000);sys.stdout.buffer.flush();time.sleep(10)'";
        let (st, llm_calls) = run_engine_case(rec, "嗯 那个 我们 明天 去 公园 吧", "我们明天去公园吧。");
        assert_eq!(st.state, "ready", "{st:?}");
        assert_eq!(st.text, "我们明天去公园吧。");
        assert_eq!(st.raw, "嗯那个我们明天去公园吧");
        assert!(st.llm_used);
        assert_eq!(llm_calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    #[cfg(unix)]
    fn llm_failure_falls_back_to_raw() {
        let rec = "python3 -c 'import sys,time;sys.stdout.buffer.write(b\"\\x00\\x10\"*8000);sys.stdout.buffer.flush();time.sleep(10)'";
        // LLM 指向死端口：连接失败 → 回退原文；ASR 走假常驻 server
        let dir = tmp_dir("fallback");
        let recp = write_script(&dir, "rec.sh", rec);
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.record_cmd = Some(recp.to_string_lossy().into_owned());
        cfg.asr_server = Some(fake_asr_server(
            "你好 世界",
            Arc::new(std::sync::Mutex::new(Vec::new())),
            Duration::ZERO,
        ));
        cfg.llm_timeout = Duration::from_millis(300);
        let eng = VoiceEngine::new(cfg);
        eng.start().unwrap();
        thread::sleep(Duration::from_millis(150));
        eng.stop().unwrap();
        let mut last = Status::default();
        for _ in 0..100 {
            thread::sleep(Duration::from_millis(50));
            last = eng.poll();
            if last.state == "ready" || last.state == "error" {
                break;
            }
        }
        assert_eq!(last.state, "ready", "{last:?}");
        assert_eq!(last.text, "你好世界");
        assert!(!last.llm_used);
    }

    /// 云端 ASR 的音频编码：RFC 4648 标准向量（含 1/2/3 字节尾组长短与填充）。
    #[test]
    fn base64_encode_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    // ---- 编辑窗确认制（2026-12-22）：Confirming 状态机（进程级 env
    // LINGXI_VOICE_EDITOR 只在本组用例读写且互斥——env 是进程全局，并行
    // 互踩；editor_commit 仅此处开，其余用例 cfg 直投不受扰）----
    static EDITOR_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// 引擎级公共驱动（editor_commit=true）：录 0.5s 假音频到 Confirming，
    /// 返回引擎与首个非 recording/processing 的 poll 结果。
    #[cfg(unix)]
    fn run_to_confirm(
        dir: &Path,
        editor_prog: &str,
    ) -> (VoiceEngine, Status) {
        let rec = "python3 -c 'import sys,time;sys.stdout.buffer.write(b\"\\x00\\x10\"*8000);sys.stdout.buffer.flush();time.sleep(10)'";
        let recp = write_script(dir, "rec.sh", rec);
        let (url, _count) = fake_llm(
            r#"{"choices":[{"message":{"content":"我们明天去公园吧。"}}]}"#,
        );
        let mut cfg = test_cfg(dir, &url);
        cfg.record_cmd = Some(recp.to_string_lossy().into_owned());
        cfg.asr_server = Some(fake_asr_server(
            "嗯 那个 我们 明天 去 公园 吧",
            Arc::new(std::sync::Mutex::new(Vec::new())),
            Duration::ZERO,
        ));
        cfg.editor_commit = true;
        std::env::set_var("LINGXI_VOICE_EDITOR", editor_prog);
        let eng = VoiceEngine::new(cfg);
        eng.start().unwrap();
        thread::sleep(Duration::from_millis(150));
        eng.stop().unwrap();
        let mut last = Status::default();
        for _ in 0..100 {
            thread::sleep(Duration::from_millis(50));
            last = eng.poll();
            if last.state == "confirming" || last.state == "ready" || last.state == "error" {
                break;
            }
        }
        (eng, last)
    }

    /// 确认主流程：Confirming → confirm 改后文本 → Ready 交付编辑版；
    /// 确认中 start/stop 被拒（编辑窗互斥）；poll 捎带 target 不炸。
    #[test]
    #[cfg(unix)]
    fn editor_confirm_flow_edited_text_delivered() {
        let _g = EDITOR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tmp_dir("edconfirm");
        // stub：挂 6s 模拟编辑窗在屏（stdin 写放线程写完即走）
        let stub = write_script(&dir, "hold.sh", "#!/bin/sh\nsleep 6\n");
        let (eng, st) = run_to_confirm(&dir, &stub.to_string_lossy());
        assert_eq!(st.state, "confirming", "{st:?}");
        assert!(st.text.is_empty(), "Confirming 态不交付 {st:?}");
        // 确认中：不开新会话、不「取结果」
        assert!(eng.start().is_err(), "Confirming 中 start 应被拒");
        assert!(eng.stop().is_err(), "Confirming 中 stop 应被拒");
        // poll 捎带焦点程序名（页脚目标更新路径）不炸
        let s = eng.poll_with_target(Some("org.gnome.TextEditor"));
        assert_eq!(s.state, "confirming");
        // 助手回传改后文本 → Ready 交付编辑版
        eng.confirm("我们明天去公园吧！确认版").unwrap();
        let s = eng.poll_with_target(Some("org.gnome.TextEditor"));
        assert_eq!(s.state, "ready", "{s:?}");
        assert_eq!(s.text, "我们明天去公园吧！确认版");
        // 交付一次性：再 poll 归 idle
        assert_eq!(eng.poll().state, "idle");
    }

    /// 空文本确认 = 取消（win 同款）；取消后 confirm 再来 = 明确拒绝。
    #[test]
    #[cfg(unix)]
    fn editor_confirm_empty_cancels_and_late_confirm_rejected() {
        let _g = EDITOR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tmp_dir("edcancel");
        let stub = write_script(&dir, "hold.sh", "#!/bin/sh\nsleep 6\n");
        let (eng, st) = run_to_confirm(&dir, &stub.to_string_lossy());
        assert_eq!(st.state, "confirming", "{st:?}");
        eng.confirm("   ").unwrap(); // 空文本 → cancel 路径
        assert_eq!(eng.poll().state, "idle");
        assert!(eng.confirm("迟到文本").is_err(), "取消后 confirm 应被拒");
    }

    /// Ready 无人取件限期（2026-12-23 实机楔死自愈）：addon 轮询链断时
    /// ready 永挂——server 到期归 Idle，文本就地丢弃（不落盘不打印，隐私
    /// 红线），poll/confirm 无残留。
    #[test]
    #[cfg(unix)]
    fn ready_expires_to_idle_when_unpicked() {
        let _g = EDITOR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tmp_dir("edexpiry");
        let stub = write_script(&dir, "hold.sh", "#!/bin/sh\nsleep 6\n");
        let (eng, _st) = run_to_confirm(&dir, &stub.to_string_lossy());
        eng.confirm("限期版文本").unwrap();
        assert_eq!(eng.shared.inner.lock().unwrap().state.phase, Phase::Ready);
        // test_cfg 限期 1s；不 poll（模拟 addon 轮询链已死）
        std::thread::sleep(Duration::from_millis(1600));
        {
            let inner = eng.shared.inner.lock().unwrap();
            assert_eq!(inner.state.phase, Phase::Idle);
            assert!(inner.state.text.is_empty(), "过期文本不保留（不落盘）");
        }
        // 过期后无残留：confirm 拒绝、poll 仍 idle
        assert!(eng.confirm("x").is_err());
        assert_eq!(eng.poll().state, "idle");
    }

    /// 助手进程异常退出（Confirming 中崩了）→ 明示错误「编辑窗已关闭，
    /// 未上屏」，无静默丢失路径。
    #[test]
    #[cfg(unix)]
    fn editor_crash_reports_error_without_silent_drop() {
        let _g = EDITOR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tmp_dir("edcrash");
        // /bin/sleep 无参数 = 立即退出（模拟崩溃；写 stdin 由写放线程兜住）
        let (eng, st) = run_to_confirm(&dir, "/bin/sleep");
        // 看门狗 200ms 粒度，最多等 5s 翻到 error
        let mut last = st;
        for _ in 0..100 {
            if last.state == "error" {
                break;
            }
            thread::sleep(Duration::from_millis(50));
            last = eng.poll();
        }
        assert_eq!(last.state, "error", "{last:?}");
        assert!(last.error.contains("编辑窗已关闭"), "{last:?}");
    }

    /// 助手缺失（env 指向不存在路径）→ worker 回退 Ready 直投（原文本），
    /// addon 无感——对齐 win「编辑窗缺席直注入」降级。
    #[test]
    #[cfg(unix)]
    fn editor_missing_falls_back_to_direct_ready() {
        let _g = EDITOR_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tmp_dir("edmissing");
        let (eng, st) = run_to_confirm(&dir, "/nonexistent/lingxi-voice-editor-stub");
        // run_to_confirm 首见 confirming 即返回，回退 Ready 紧随其后——继续轮
        let mut last = st;
        for _ in 0..100 {
            if last.state == "ready" || last.state == "error" {
                break;
            }
            thread::sleep(Duration::from_millis(50));
            last = eng.poll();
        }
        assert_eq!(last.state, "ready", "{last:?}");
        assert_eq!(last.text, "我们明天去公园吧。");
    }

    #[test]
    #[cfg(unix)]
    fn too_short_recording_is_error() {
        let dir = tmp_dir("short");
        let rec = write_script(&dir, "rec.sh", "#!/bin/sh\nprintf '\\000\\000' >/dev/null\nexit 0\n");
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.record_cmd = Some(rec.to_string_lossy().into_owned());
        let eng = VoiceEngine::new(cfg);
        // 脚本立刻退出 → start 的 100ms 探测会报错；这里允许任一错误路径
        if eng.start().is_ok() {
            thread::sleep(Duration::from_millis(150));
            eng.stop().unwrap();
            let mut last = Status::default();
            for _ in 0..50 {
                thread::sleep(Duration::from_millis(50));
                last = eng.poll();
                if last.state == "error" || last.state == "ready" {
                    break;
                }
            }
            assert_eq!(last.state, "error", "{last:?}");
        }
    }

    /// 死锁回归（2026-11 修复）：录音进程"先写一段 PCM 再立刻退出"。
    /// 旧实现 start() 持 inner 锁做 100ms 早期探测——reader 已读到数据并
    /// 卡在 broadcast 的锁上，探测路径 join(reader) 与之互等，永久挂死。
    /// 修复后（放锁启动 + generation 双检）start 必须能正常返回。
    #[test]
    #[cfg(unix)]
    fn burst_then_exit_recorder_does_not_deadlock() {
        let dir = tmp_dir("burstexit");
        // 写 32000 字节（约 1s PCM，非静音）后立即退出，不再 sleep
        let rec = "python3 -c 'import sys;sys.stdout.buffer.write(b\"\\x00\\x10\"*16000);sys.stdout.buffer.flush()'";
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.record_cmd = Some(rec.to_string());
        let eng = VoiceEngine::new(cfg);
        // 本测试的价值在于"不挂死"；进程通常 <100ms 退出 → Err(立即退出)，
        // 慢机器上若探测窗口内仍存活则 Ok（随后 cancel 收尾）。
        if eng.start().is_ok() {
            eng.cancel();
        }
        assert_eq!(eng.poll().state, "idle");
    }

    #[test]
    #[cfg(unix)]
    fn cancel_invalidates_pending_result() {
        let rec = "python3 -c 'import sys,time;sys.stdout.buffer.write(b\"\\x00\\x10\"*8000);sys.stdout.buffer.flush();time.sleep(10)'";
        let dir = tmp_dir("cancel");
        let recp = write_script(&dir, "rec.sh", rec);
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.llm_disabled = true;
        cfg.record_cmd = Some(recp.to_string_lossy().into_owned());
        // 延迟 1s 应答：cancel 必须落在转写进行中（原 CLI 版用 sleep 脚本同义）
        cfg.asr_server = Some(fake_asr_server(
            "你好",
            Arc::new(std::sync::Mutex::new(Vec::new())),
            Duration::from_secs(1),
        ));
        let eng = VoiceEngine::new(cfg);
        eng.start().unwrap();
        thread::sleep(Duration::from_millis(120));
        eng.stop().unwrap();
        eng.cancel();
        thread::sleep(Duration::from_millis(400));
        assert_eq!(eng.poll().state, "idle");
    }

    #[test]
    fn disabled_engine_reports_reason() {
        let mut cfg = Config::from_env();
        cfg.enabled = false;
        cfg.disabled_reason = Some("测试禁用".into());
        let eng = VoiceEngine::new(cfg);
        assert!(!eng.enabled());
        assert_eq!(eng.start().unwrap_err(), "测试禁用");
    }

    #[test]
    fn rms_of_pcm_is_normalized() {
        assert_eq!(rms_of_pcm(&[]), 0.0);
        assert_eq!(rms_of_pcm(&[0, 0, 0, 0]), 0.0);
        // 恒定 ±100：均方根 = 100（0..=32767 尺度，原始值）
        let pcm: Vec<u8> = [100i16, -100, 100, -100]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        assert!((rms_of_pcm(&pcm) - 100.0).abs() < 0.01);
        assert!((rms_of_pcm(&[0xFF, 0x7F]) - 32767.0).abs() < 0.01);
    }

    #[test]
    // A24 静音自动停：开口前不判停、开口武装后静音满窗判停、再开口清零、
    // stop_ms=0 恒关；短促声响（一声点击）不武装。
    fn vad_silence_auto_stop() {
        let mut v = VadTrack::default();
        let t0 = Instant::now();
        // 未开口：静音再久也不判停（触发后先想再说）
        vad_update(&mut v, 0.001, 0.012, t0, 64);
        assert_eq!(v.spoken_ms, 0);
        assert!(!vad_should_stop(&v, 2000, t0 + Duration::from_secs(10)));
        // 单块声响（<武装阈值）不算开口：一声点击不触发 2s 自动停
        vad_update(&mut v, 0.2, 0.012, t0 + Duration::from_millis(100), 64);
        assert!(!vad_should_stop(&v, 2000, t0 + Duration::from_millis(2200)));
        // 开口累计达标：silence 清零、武装
        vad_update(&mut v, 0.2, 0.012, t0 + Duration::from_millis(200), 128);
        assert!(v.spoken_ms >= VAD_SPEAK_ARM_MS);
        assert!(v.silence_since.is_none());
        // 开口后的静音：满 stop_ms 才判停
        vad_update(&mut v, 0.0, 0.012, t0 + Duration::from_millis(250), 64);
        assert!(!vad_should_stop(&v, 2000, t0 + Duration::from_millis(700)));
        assert!(vad_should_stop(&v, 2000, t0 + Duration::from_millis(2251)));
        // 再开口：静音段重新累计
        vad_update(&mut v, 0.3, 0.012, t0 + Duration::from_millis(1000), 64);
        assert!(!vad_should_stop(&v, 2000, t0 + Duration::from_millis(2100)));
        vad_update(&mut v, 0.0, 0.012, t0 + Duration::from_millis(1200), 64);
        assert!(vad_should_stop(&v, 2000, t0 + Duration::from_millis(3201)));
        // stop_ms=0：恒不判停（开关关）
        assert!(!vad_should_stop(&v, 0, t0 + Duration::from_secs(60)));
    }

    #[test]
    // A24 静音自动停量纲回归：rms_of_pcm 返回 0..=32767，除以 32768.0 后
    // 才与 silence_rms（默认 0.012）匹配；底噪 ±50 须判静音、人声 ±2000 须判开口。
    fn vad_silence_pcm_scale_aligned() {
        let quiet: Vec<u8> = [50i16, -50, 50, -50]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let speech: Vec<u8> = [2000i16, -2000, 2000, -2000]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let mut v = VadTrack::default();
        let t0 = Instant::now();
        // 底噪 ±50（归一 ≈0.0015 < 0.012）不判开口
        vad_update(&mut v, rms_of_pcm(&quiet) / 32768.0, 0.012, t0, 64);
        assert_eq!(v.spoken_ms, 0);
        // 人声 ±2000（归一 ≈0.061 >= 0.012）累计开口（64+128 ≥ 武装阈值）
        vad_update(
            &mut v,
            rms_of_pcm(&speech) / 32768.0,
            0.012,
            t0 + Duration::from_millis(100),
            64,
        );
        vad_update(
            &mut v,
            rms_of_pcm(&speech) / 32768.0,
            0.012,
            t0 + Duration::from_millis(150),
            128,
        );
        assert!(v.spoken_ms >= VAD_SPEAK_ARM_MS);
        // 开口后回到 ±50 底噪，满 2000ms 判停
        vad_update(
            &mut v,
            rms_of_pcm(&quiet) / 32768.0,
            0.012,
            t0 + Duration::from_millis(200),
            64,
        );
        assert!(vad_should_stop(&v, 2000, t0 + Duration::from_millis(2201)));
    }

    /// 尾静音裁剪（2026-12-21 审查修复）：自动停固定带 ~2s 尾静音，裁到
    /// keep 余量防 whisper 尾部字幕幻觉；整段静音不动（交回上层报错）。
    #[test]
    fn tail_silence_trimmed_but_whole_silence_kept() {
        let speech = vec![0x00u8, 0x10].repeat(16000); // 1s @4096 幅度
        let silence = vec![0u8; 16000 * 2 * 3]; // 3s 全零
        let pcm = [speech, silence].concat();
        let out = trim_tail_silence(&pcm, 0.012, 300);
        // 块粒度（64ms）裁剪：保留 = 300ms 余量 + 不足一个块的静音取整
        assert!(out.len() >= 32000 + 9600);
        assert!(
            out.len() <= 32000 + 9600 + 2048,
            "left={}",
            out.len()
        );
        // 全零：裁不动（原样返回，由 has_signal/太短判定报错）
        let all_silence = vec![0u8; 32000];
        assert_eq!(trim_tail_silence(&all_silence, 0.012, 300).len(), 32000);
    }

    #[test]
    fn cleanup_sanitize_multiline_and_selfcorrection() {
        // 列表化多行输出：换行保留、长度比例按去换行文本算
        let raw = "第一步打开设置第二步点网络第三步选代理";
        assert_eq!(
            sanitize_cleanup("1. 打开设置\n\n2. 点网络\n3. 选代理", raw).unwrap(),
            "1. 打开设置\n2. 点网络\n3. 选代理"
        );
        // 自我纠正删减：输出可以比原文短，但不低于 1/4
        let raw2 = "不对不对我是说我们明天去公园吧好不好";
        assert!(sanitize_cleanup("我们明天去公园吧。", raw2).is_some());
        let raw3 = "今天天气很好我们出去玩吧然后晚上吃火锅再看电影最后回家";
        assert!(sanitize_cleanup("好", raw3).is_none(), "过度删减仍要拒绝");
        // 中英混合：中文在场即可（英文保留不翻译由 prompt 保证）
        let raw4 = "打开 GitHub 然后 pull request";
        assert!(sanitize_cleanup("打开 GitHub 然后 pull request。", raw4).is_some());
    }

    /// A29 面板在线标志（2026-12-23）：voice_watch 有订阅者 → poll.panel=true
    /// （addon 据此文本框零提示、胶囊独占）；注销后回落 false（preedit 兜底）。
    #[test]
    fn poll_panel_flag_follows_watchers() {
        let dir = tmp_dir("panel");
        let (url, _count) = fake_llm(r#"{"choices":[{"message":{"content":"好"}}]}"#);
        let eng = VoiceEngine::new(test_cfg(&dir, &url));
        assert!(!eng.poll().panel, "无订阅者时 panel=false");
        let (id, _rx) = eng.watch();
        assert!(eng.poll().panel, "有订阅者时 panel=true");
        eng.unwatch(id);
        assert!(!eng.poll().panel, "注销后 panel 回落 false");
        // LINGXI_VOICE_PANEL 注入覆盖（E2E 确定性用）：=0 有订阅者也报
        // 缺席（基线段 preedit 兜底口径）；=1 无订阅者也报在线（面板组）。
        let mut cfg0 = test_cfg(&dir, &url);
        cfg0.panel_override = Some(false);
        let eng0 = VoiceEngine::new(cfg0);
        let (id0, _rx0) = eng0.watch();
        assert!(!eng0.poll().panel, "注入=0：有订阅者也报缺席");
        eng0.unwatch(id0);
        let mut cfg1 = test_cfg(&dir, &url);
        cfg1.panel_override = Some(true);
        let eng1 = VoiceEngine::new(cfg1);
        assert!(eng1.poll().panel, "注入=1：无订阅者也报在线");
    }

    #[test]
    #[cfg(unix)]
    fn watch_stream_emits_level_partial_final_idle() {
        let dir = tmp_dir("watch");
        // 持续写非零 PCM（每 50ms 一块 3200B，共 1.5s），然后挂起等 kill。
        // 字节序注意: \x00\x10 = i16 4096（高于哑麦阈值 32）；写反会被判“没采到声音”。
        let rec = "python3 -c 'import sys,time\nfor _ in range(30):\n"
            .to_string()
            + "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
            + "time.sleep(10)'";
        let (url, _count) =
            fake_llm(r#"{"choices":[{"message":{"content":"我们明天去公园。"}}]}"#);
        let mut cfg = test_cfg(&dir, &url);
        cfg.record_cmd = Some(rec);
        cfg.partial_ms = 500; // 快速触发流式转写
        cfg.llm_disabled = true; // 最终文本 = ASR 原文，简化断言
        cfg.asr_server = Some(fake_asr_server(
            "嗯 我们 明天 去 公园",
            Arc::new(std::sync::Mutex::new(Vec::new())),
            Duration::ZERO,
        ));
        let eng = VoiceEngine::new(cfg);
        let (_id, rx) = eng.watch();
        eng.start().unwrap();

        // 录音阶段：phase:recording、非零 level、partial 文本
        let mut saw_recording = false;
        let mut saw_level = false;
        let mut saw_partial = String::new();
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline {
            let Ok(line) = rx.recv_timeout(Duration::from_millis(200)) else {
                continue;
            };
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            match v["type"].as_str().unwrap_or("") {
                "phase" if v["phase"] == "recording" => saw_recording = true,
                "level" if v["rms"].as_f64().unwrap_or(0.0) > 0.0 => saw_level = true,
                "partial" => saw_partial = v["text"].as_str().unwrap_or("").to_string(),
                _ => {}
            }
            if saw_recording && saw_level && !saw_partial.is_empty() {
                break;
            }
        }
        assert!(saw_recording, "未收到 phase:recording 事件");
        assert!(saw_level, "未收到非零电平事件");
        assert_eq!(saw_partial, "嗯我们明天去公园");

        // 结束：final（llm_disabled → text=ASR 原文）在 worker 完成时广播；
        // idle 在 poll 取走结果后广播。
        eng.stop().unwrap();
        let mut last = Status::default();
        for _ in 0..100 {
            thread::sleep(Duration::from_millis(50));
            last = eng.poll();
            if last.state == "ready" || last.state == "error" {
                break;
            }
        }
        assert_eq!(last.state, "ready", "{last:?}");
        let mut saw_final = false;
        let mut saw_idle = false;
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && !(saw_final && saw_idle) {
            let Ok(line) = rx.recv_timeout(Duration::from_millis(200)) else {
                continue;
            };
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            match v["type"].as_str().unwrap_or("") {
                "final" => {
                    saw_final = true;
                    assert_eq!(v["text"].as_str().unwrap(), "嗯我们明天去公园");
                    assert!(!v["llm_used"].as_bool().unwrap());
                }
                "idle" => saw_idle = true,
                _ => {}
            }
        }
        assert!(saw_final, "未收到 final 事件");
        assert!(saw_idle, "未收到 idle 事件");
    }

    #[test]
    #[cfg(unix)]
    fn watch_snapshot_recovers_mid_session() {
        // 模拟扩展中途接入：录音进行中订阅，第一条快照应带 phase=recording
        // 与已产生的 partial 文本，面板据此恢复显示。
        let dir = tmp_dir("watch2");
        let rec = "python3 -c 'import sys,time\nfor _ in range(30):\n"
            .to_string()
            + "    sys.stdout.buffer.write(b\"\\x00\\x10\"*1600);sys.stdout.buffer.flush();time.sleep(0.05)\n"
            + "time.sleep(10)'";
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.record_cmd = Some(rec);
        cfg.partial_ms = 500;
        cfg.llm_disabled = true;
        cfg.asr_server = Some(fake_asr_server(
            "我们明天去公园",
            Arc::new(std::sync::Mutex::new(Vec::new())),
            Duration::ZERO,
        ));
        let eng = VoiceEngine::new(cfg);
        eng.start().unwrap();
        // 等 partial 产出（poll 的 partial 字段非空即为证）
        let mut partial = String::new();
        for _ in 0..40 {
            thread::sleep(Duration::from_millis(100));
            let st = eng.poll();
            partial = st.partial.clone();
            if !partial.is_empty() {
                break;
            }
        }
        assert_eq!(partial, "我们明天去公园");
        let (_id, rx) = eng.watch();
        let first = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let v: serde_json::Value = serde_json::from_str(&first).unwrap();
        assert_eq!(v["type"].as_str().unwrap(), "phase");
        assert_eq!(v["phase"].as_str().unwrap(), "recording");
        assert_eq!(v["partial"].as_str().unwrap(), "我们明天去公园");
        eng.cancel();
    }

    // ==== P4 第二批：语音编辑（口述指令改写上一段上屏）====

    #[test]
    fn edit_prompt_shape() {
        let p = build_edit_prompt("改短一点", "今天开会聊了新功能的规划");
        assert!(p.contains("今天开会聊了新功能的规划"), "{p}");
        assert!(p.contains("改短一点"), "{p}");
        assert!(p.contains("只输出改写结果"), "{p}");
    }

    #[test]
    fn sanitize_edit_bounds() {
        let target = "今天开会聊了新功能的规划然后大家讨论了一下觉得可以下周再看看";
        // 正常改写
        assert_eq!(
            sanitize_edit("今天开会讨论了新功能规划，下周再看。", target, false).unwrap(),
            "今天开会讨论了新功能规划，下周再看。"
        );
        // 噪声清洗（围栏/前缀）与 sanitize_cleanup 同源，另认改写类前缀
        assert_eq!(
            sanitize_edit("改写后：\n```\n今天开会讨论新功能。\n```", target, false).unwrap(),
            "今天开会讨论新功能。"
        );
        // "改短点"：允许大幅缩短（无下限比例）
        assert_eq!(sanitize_edit("开会", target, false).unwrap(), "开会");
        // 空输出 / 中文原文配纯英文输出 → 判负
        assert!(sanitize_edit("", target, false).is_none());
        assert!(sanitize_edit("meeting", target, false).is_none());
        // N2: 同样的纯英文输出，翻译动作放行（cjk_free=true）
        assert_eq!(
            sanitize_edit("meeting", target, true).unwrap(),
            "meeting"
        );
        // 失控上界（> target*3+30）——翻译动作下照常生效
        assert!(sanitize_edit(&target.repeat(5), target, false).is_none());
        assert!(sanitize_edit(&target.repeat(5), target, true).is_none());
        // AI 拒绝话术
        assert!(sanitize_edit("抱歉，我无法完成改写。", target, false).is_none());
    }

    /// N2 动作词表: 各动作命中、否定式豁免、未命中走自由指令。
    #[test]
    fn edit_action_vocabulary() {
        let cases = [
            ("更正式", "把原文改写为更正式的书面语"),
            ("正式一点", "把原文改写为更正式的书面语"),
            ("语气正式一些", "把原文改写为更正式的书面语"),
            ("改得简短一点", "把原文改写得更简短精炼"),
            ("更简洁", "把原文改写得更简短精炼"),
            ("口语化一点", "把原文改写为更口语自然的说法"),
            ("帮我列表化", "把原文整理成条目式列表"),
            ("翻译成英文", "把原文完整翻译成英文"),
            ("把这段译成中文", "把原文完整翻译成简体中文"),
        ];
        for (spoken, canon_prefix) in cases {
            let canon = canonicalize_action(spoken).unwrap_or_else(|| panic!("{spoken} 应命中"));
            assert!(canon.contains(canon_prefix), "{spoken} → {canon}");
        }
        // 否定式豁免（词表反向误伤防线）
        assert_eq!(canonicalize_action("不要太正式"), None);
        assert_eq!(canonicalize_action("别太简短了"), None);
        // 未命中走自由指令
        assert_eq!(canonicalize_action("把明天改成昨天"), None);
        assert_eq!(canonicalize_action("  "), None);
    }

    /// N2 端到端: 命中动作词表的口述 → 实际请求体带规范化指令（抓包）；
    /// 翻译动作放行纯英文输出（sanitize_edit cjk_free 语义贯通）。
    #[test]
    fn edit_action_flows_into_llm_request() {
        let dir = tmp_dir("n2-action");
        let target = "今天开会聊了新功能的规划";
        // "更正式" → 请求体里的指令是规范化串，不是 ASR 原话
        let (url, bodies) =
            fake_llm_cap(r#"{"choices":[{"message":{"content":"今日会议讨论了新功能的规划。"}}]}"#);
        let cfg = test_cfg(&dir, &url);
        rewrite(&cfg, "帮我改得更正式一点", target).unwrap();
        let last = bodies.lock().unwrap().last().unwrap().clone();
        let v: serde_json::Value = serde_json::from_str(&last).unwrap();
        let user = v["messages"][1]["content"].as_str().unwrap();
        assert!(user.contains("更正式的书面语"), "请求体应带规范化指令: {user}");
        assert!(!user.contains("帮我改得更正式一点"), "ASR 原话不应透传: {user}");
        // 翻译成英文：纯英文输出被放行
        let (url2, _) =
            fake_llm_cap(r#"{"choices":[{"message":{"content":"We discussed the plan for the new feature at today's meeting."}}]}"#);
        let cfg2 = test_cfg(&dir, &url2);
        let out = rewrite(&cfg2, "翻译成英文", target).unwrap();
        assert!(out.starts_with("We discussed"), "翻译输出应放行: {out}");
        // 非翻译动作的纯英文输出仍判负（原文语义被毁）
        let (url3, _) =
            fake_llm_cap(r#"{"choices":[{"message":{"content":"all english no cjk text"}}]}"#);
        let cfg3 = test_cfg(&dir, &url3);
        assert!(rewrite(&cfg3, "改短一点", target).is_err(), "非翻译动作纯英文应判负");
    }

    #[test]
    #[cfg(unix)]
    fn edit_start_validations() {
        let dir = tmp_dir("editval");
        let cfg = test_cfg(&dir, "http://127.0.0.1:1");
        let eng = VoiceEngine::new(cfg);
        // 空/纯空白目标
        assert_eq!(eng.start_edit(""), Err("没有可改写的上一段文本".to_string()));
        assert_eq!(
            eng.start_edit("   "),
            Err("没有可改写的上一段文本".to_string())
        );
        // 超长（>1000 字）
        let long = "好".repeat(1001);
        assert!(eng.start_edit(&long).unwrap_err().contains("太长"));
        // 恰 1000 字放行（会真启动录音，立即 cancel 收尾）
        let ok = "好".repeat(1000);
        eng.start_edit(&ok).unwrap();
        eng.cancel();
        // LLM 关闭时编辑模式直接拒绝（改写没有"回退"语义，宁可不录）
        let dir2 = tmp_dir("editval2");
        let mut cfg2 = test_cfg(&dir2, "http://127.0.0.1:1");
        cfg2.llm_disabled = true;
        let eng2 = VoiceEngine::new(cfg2);
        assert!(eng2.start_edit("原文").unwrap_err().contains("LLM"));
        // 普通语音不受 LLM 关闭影响（整理会回退原文）
        eng2.start().unwrap();
        eng2.cancel();
    }

    /// 引擎级编辑流：假 ASR 出指令 + 假 LLM 改写 → ready 且 text=改写、
    /// poll 带 edit 标记；口述标点**不**作用于改写结果；垃圾响应 → error
    /// （**不回退原文**），错误信息带"改写"。
    #[test]
    #[cfg(unix)]
    fn edit_flow_rewrite_success_and_never_fallback() {
        let run = |llm_resp: &str| -> Status {
            let dir = tmp_dir("editflow");
            let rec = write_script(
                &dir,
                "rec.sh",
                "python3 -c 'import sys,time;sys.stdout.buffer.write(b\"\\x00\\x10\"*8000);sys.stdout.buffer.flush();time.sleep(10)'",
            );
            let (url, _bodies) = fake_llm_cap(llm_resp);
            let mut cfg = test_cfg(&dir, &url);
            cfg.record_cmd = Some(rec.to_string_lossy().into_owned());
            cfg.asr_server = Some(fake_asr_server(
                "改短一点",
                Arc::new(std::sync::Mutex::new(Vec::new())),
                Duration::ZERO,
            ));
            let eng = VoiceEngine::new(cfg);
            eng.start_edit("上一段原文").unwrap();
            thread::sleep(Duration::from_millis(150));
            eng.stop().unwrap();
            let mut st = Status::default();
            for _ in 0..100 {
                thread::sleep(Duration::from_millis(50));
                st = eng.poll();
                if matches!(st.state.as_str(), "ready" | "error") {
                    break;
                }
            }
            st
        };
        // 成功路径：LLM 返回值含"逗号"字样 → 验证口述标点规则**不**作用于改写
        let st = run(r#"{"choices":[{"message":{"content":"这里是逗号测试"}}]}"#);
        assert_eq!(st.state, "ready", "{st:?}");
        assert_eq!(st.text, "这里是逗号测试", "口述标点不应作用于改写结果");
        assert!(st.edit, "poll 应带 edit 标记");
        assert!(st.llm_used);
        // 失败路径：垃圾响应 → error，不回退原文
        let st2 = run("not json at all");
        assert_eq!(st2.state, "error", "{st2:?}");
        assert!(st2.error.contains("改写"), "{}", st2.error);
        assert_ne!(st2.text, "上一段原文");
    }

    /// 编辑模式会话的 watch 事件带 mode=edit（胶囊面板"改写"徽标数据源）。
    #[test]
    #[cfg(unix)]
    fn edit_mode_marks_watch_events() {
        let dir = tmp_dir("editwatch");
        let rec = write_script(
            &dir,
            "rec.sh",
            "python3 -c 'import sys,time;sys.stdout.buffer.write(b\"\\x00\\x10\"*8000);sys.stdout.buffer.flush();time.sleep(10)'",
        );
        let mut cfg = test_cfg(&dir, "http://127.0.0.1:1");
        cfg.record_cmd = Some(rec.to_string_lossy().into_owned());
        let eng = VoiceEngine::new(cfg);
        eng.start_edit("上一段原文").unwrap();
        let (_id, rx) = eng.watch();
        let first = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let v: serde_json::Value = serde_json::from_str(&first).unwrap();
        assert_eq!(v["type"].as_str().unwrap(), "phase");
        assert_eq!(v["phase"].as_str().unwrap(), "recording");
        assert_eq!(v["mode"].as_str().unwrap(), "edit");
        eng.cancel();
    }
}
