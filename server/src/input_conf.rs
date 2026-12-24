//! R9 输入配置（双拼方案 + 模糊音）：input.conf 解析 + Query 臂热重载。
//!
//! 文件落点与 cloud-llm.conf 同族（server/src/paths.rs::config_dir）：
//!   unix     ~/.config/lingxi/input.conf
//!   windows  %LOCALAPPDATA%\lingxi\input.conf
//! 行格式同款：`key = value`、`#` 注释、空行忽略。键认中英文：
//!
//! ```text
//! # 双拼方案：全拼(缺省) | 小鹤 | 自然码 | 微软（flypy/zrm/mspy/quanpin 也认）
//! 方案 = 全拼
//! # 模糊音：逗号分组 zh-z,ch-c,sh-s,n-l,l-r,f-h,an-ang,en-eng,in-ing,
//! #         ian-iang,uan-uang；all/全部 = 全开；缺省 = 关
//! 模糊音 =
//! # 语音多行提交：缺省开 = 语音/语音改写上屏时保留整理输出的分行（摊开
//! # 逐段提交，40ms/段独立成帧；应用不认换行符提交时退化为行拼接，
//! # 内容仍完整）；写 0 = 退回压平单行
//! 语音多行提交 = 1
//! # 句尾联想（A19，2026-12-06）：缺省关 = 上屏后不出联想词；写 1 = 上屏
//! # 后候选窗出下一个词（词库成组词+个人邻接对，分号/数字续选链式；
//! # 任何字母键清空联想回到正常打字）
//! 句尾联想 = 0
//! # 联想词库门槛（A19 降噪，2026-12-07 主人实机拍板「过于活跃」）：句尾
//! # 联想词库成组词的参与门槛，词条权重 < 此值不进联想池。缺省 50000 =
//! # 只留成语/俗语级强搭配（生日快乐 58750 仍弹、生日蛋糕 2 万不弹）；
//! # 写 10000 = 恢复常弹口径。个人邻接对/学习词条不受影响
//! 联想词库门槛 = 50000
//! # 联想最短词长（A19 降噪二，同日拍板「单字不弹」）：上屏词字数 <
//! # 此值不弹联想窗（个人对挖掘/学习照常，只拦弹窗）。缺省 2 = 单字
//! # （的/了/是）不弹；写 1 = 恢复「任何词都弹」
//! 联想最短词长 = 2
//! # 语音静音停毫秒（2026-12-22 两端对齐，缺省 2000=win 同款）：说话之后
//! # 的连续静音达此时长自动结束录音进入识别；0 = 关。env
//! # LINGXI_VOICE_SILENCE_STOP_MS 显式设置优先于本值
//! 语音静音停毫秒 = 2000
//! # 语音编辑窗（2026-12-22 两端对齐引入；2026-12-24 主人拍板缺省反转：
//! #   缺省关=识别整理完直接上屏，编辑窗确认制转可选——调试期工具，功能
//! #   成熟后日常直投）。写 1 = 开回确认制（识别完弹可编辑窗；win 配置
//! #   编辑器「语音」页开关写同一把钥匙）。经 voice_poll 的 editor 字段
//! #   下发 addon
//! 语音编辑窗 = 1
//! # 语音本地识别（2026-12-22，缺省开）：写 0 = 转写跳过本地 whisper
//! # server 直走云端识别链（cloud-asr.conf），不用停 whisper-server 进程
//! 语音本地识别 = 1
//! ```
//!
//! 热重载：server 主流程在 Query 分发前调 `poll_global`（300ms 节流的
//! mtime 检查），文件变更即 `Engine::set_input`（纯标量换指针）。未 init
//! 的进程（协议测试、CLI 工具）poll 为空操作，读不到用户真实配置。

use crate::paths;
use lingxi_core::engine::{InputCfg, OrganizeDepth};
use lingxi_core::fuzzy::Fuzzy;
use lingxi_core::shuangpin::Scheme;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

/// 配置文件默认路径（桌面快捷方式/USAGE 文档指向此文件）。
pub fn default_path() -> PathBuf {
    paths::config_dir().join("lingxi").join("input.conf")
}

/// mtime 节流窗：按键打点频繁，stat 也别每键都来。
const POLL_INTERVAL: Duration = Duration::from_millis(300);

/// 解析配置文本。返回 (配置, 告警列表)；未知键忽略、未知值告警不致命
/// （与 cloud-llm.conf 解析同款宽容）。
pub fn parse(text: &str) -> (InputCfg, Vec<String>) {
    let mut cfg = InputCfg::default();
    let mut warnings = Vec::new();
    let mut fuzzy_spec: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_lowercase();
        let value = value.trim();
        match key.as_str() {
            "方案" | "scheme" | "双拼" => match Scheme::parse(value) {
                Some(s) => cfg.scheme = s,
                None => warnings.push(format!(
                    "方案不认识: {value}（可选 全拼/小鹤/自然码/微软）"
                )),
            },
            "模糊音" | "fuzzy" => fuzzy_spec = Some(value.to_string()),
            "语音多行提交" | "voice_multiline" => {
                cfg.voice_multiline = match value.to_lowercase().as_str() {
                    "0" | "false" | "off" | "关" => false,
                    "" | "1" | "true" | "on" | "开" => true,
                    other => {
                        warnings.push(format!(
                            "语音多行提交不认识: {other}（可选 1/0，缺省 1）"
                        ));
                        true
                    }
                };
            }
            // A19 句尾联想（2026-12-06，缺省关）：上屏后候选窗出下一个词
            // （词库成组词+个人邻接对，数据驱动；分号/数字续选链式）。
            // addon 经 query 响应 assoc_tail 标志感知，热重载即生效。
            "句尾联想" | "assoc_tail" => {
                cfg.assoc_tail = match value.to_lowercase().as_str() {
                    "" | "0" | "false" | "off" | "关" => false,
                    "1" | "true" | "on" | "开" => true,
                    other => {
                        warnings.push(format!(
                            "句尾联想不认识: {other}（可选 1/0，缺省 0）"
                        ));
                        false
                    }
                };
            }
            // A23 语音整理深度（缺省 自动）：短口语轻整理（现行为）、长口述
            // 深整理（去叹词+正式书面+条理化，sanitize 长度守门防丢内容）。
            "语音整理深度" | "voice_organize_depth" => match OrganizeDepth::parse(value) {
                Some(d) => cfg.voice_organize_depth = d,
                None => warnings.push(format!(
                    "语音整理深度不认识: {value}（可选 自动/轻/深，缺省 自动）"
                )),
            },
            // A23 深整触发字数阈值（Auto 态用，缺省 40 字）
            "语音深整阈值" | "voice_deep_min_chars" => match value.parse::<u32>() {
                Ok(n) if n > 0 => cfg.voice_deep_min_chars = n,
                _ => warnings.push(format!(
                    "语音深整阈值不认识: {value}（正整数，缺省 40）"
                )),
            },
            // A22 联想 LLM 筛选（2026-12-06，缺省关）：assoc_next 池扩 8 条，
            // :8080 在线时 LLM 按上文挑 3 个（只挑不生成，A9 同款纪律）；
            // 响应 filter 字段 pending/ready，addon 两阶段替换。
            "联想筛选" | "assoc_llm_filter" => {
                cfg.assoc_llm_filter = match value.to_lowercase().as_str() {
                    "" | "0" | "false" | "off" | "关" => false,
                    "1" | "true" | "on" | "开" => true,
                    other => {
                        warnings.push(format!(
                            "联想筛选不认识: {other}（可选 1/0，缺省 0）"
                        ));
                        false
                    }
                };
            }
            // A19 降噪门槛（2026-12-07，主人实机拍板「联想过于活跃」）：
            // 句尾联想词库成组词参与门槛，缺省 5 万只留强搭配；个人邻接对/
            // 学习词条不受影响；A17 中途联想恒 1 万不变。
            "联想词库门槛" | "assoc_dict_min_weight" => match value.parse::<f64>() {
                Ok(w) if w > 0.0 => cfg.assoc_dict_min_weight = w,
                _ => warnings.push(format!(
                    "联想词库门槛不认识: {value}（正数，缺省 50000）"
                )),
            },
            // A19 降噪二（2026-12-07，主人拍板「单字不弹」）：上屏词字数
            // 门槛，只拦弹窗下发，挖掘/学习照常。
            "联想最短词长" | "assoc_min_popup_len" => match value.parse::<u32>() {
                Ok(n) if n >= 1 => cfg.assoc_min_popup_len = n,
                _ => warnings.push(format!(
                    "联想最短词长不认识: {value}（≥1 的整数，缺省 2）"
                )),
            },
            // 2026-12-22 两端对齐：静音自动停档位（缺省 2000=win 同款；
            // 0=关）。env LINGXI_VOICE_SILENCE_STOP_MS 显式设置优先。
            "语音静音停毫秒" | "voice_silence_stop_ms" => match value.parse::<u64>() {
                Ok(n) => cfg.voice_silence_stop_ms = n,
                _ => warnings.push(format!(
                    "语音静音停毫秒不认识: {value}（非负整数毫秒，0=关，缺省 2000）"
                )),
            },
            // 语音上屏编辑窗确认制（2026-12-24 起缺省关=直投；conf 显式
            // 写 1 = 开回确认制，弹编辑窗）。
            "语音编辑窗" | "voice_editor" => {
                cfg.voice_editor = match value.to_lowercase().as_str() {
                    "" | "1" | "true" | "on" | "开" => true,
                    "0" | "false" | "off" | "关" => false,
                    other => {
                        warnings.push(format!(
                            "语音编辑窗不认识: {other}（可选 1/0，缺省 0）"
                        ));
                        false
                    }
                };
            }
            // 本地 ASR 开关（缺省开）：0 = 转写跳过本地 whisper 直走云端链。
            "语音本地识别" | "voice_local_asr" => {
                cfg.voice_local_asr = match value.to_lowercase().as_str() {
                    "" | "1" | "true" | "on" | "开" => true,
                    "0" | "false" | "off" | "关" => false,
                    other => {
                        warnings.push(format!(
                            "语音本地识别不认识: {other}（可选 1/0，缺省 1）"
                        ));
                        true
                    }
                };
            }
            _ => {}
        }
    }
    if let Some(spec) = fuzzy_spec {
        cfg.fuzzy = Fuzzy::parse(&spec, &mut warnings);
    }
    (cfg, warnings)
}

/// 「语音本地端点」键扫描（2026-12-24 主人拍板端点字段化：设置界面
/// 「本地识别端点」写入；非 InputCfg 字段——URL 只服务 voice 转写臂，
/// 不进 core 引擎，经 Watch 镜像热重载）。空值/缺失 = None（调用方
/// 落到 env 显式值或保持未配置）。与 parse 同款宽容：# 注释跳过、trim。
pub fn scan_local_asr_url(text: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            if k == "语音本地端点" || k.eq_ignore_ascii_case("voice_local_asr_url") {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

/// 读配置文件；不存在/不可读 → None（调用方保持缺省）。
pub fn load_file(path: &Path) -> Option<InputCfg> {
    let text = std::fs::read_to_string(path).ok()?;
    let (cfg, warnings) = parse(&text);
    for w in warnings {
        eprintln!("lingxi-server: input.conf {w}");
    }
    Some(cfg)
}

struct Watch {
    path: PathBuf,
    mtime: Option<SystemTime>,
    last_poll: Instant,
    /// 最近一次装载的语音多行提交开关（voice_poll 臂读取；engine 不用它）。
    voice_multiline: bool,
    /// A23 语音整理深度/阈值（voice 清理臂读取；engine 不用它们）。
    voice_organize_depth: OrganizeDepth,
    voice_deep_min_chars: u32,
    /// 2026-12-22 两端对齐三键（voice 臂读取；engine 不用它们）：
    /// 静音自动停档位 / 编辑窗确认制 / 本地 ASR 开关。
    voice_silence_stop_ms: u64,
    voice_editor: bool,
    voice_local_asr: bool,
    /// 「语音本地端点」（2026-12-24 端点字段化；voice 启用门/转写臂读取）。
    voice_local_asr_url: Option<String>,
}

/// LINGXI_INPUT_CONF 指定路径（双平台换机/测试用），未设走 default_path。
pub fn watch_path() -> PathBuf {
    std::env::var_os("LINGXI_INPUT_CONF")
        .map(PathBuf::from)
        .unwrap_or_else(default_path)
}

static WATCH: OnceLock<Mutex<Option<Watch>>> = OnceLock::new();

/// main 启动时装载：读一次配置并 set_input + 打日志。未调用的进程
/// （协议测试、CLI 诊断）poll 为空操作——测试不读用户真实配置。
pub fn init(engine: &lingxi_core::Engine) {
    let path = watch_path();
    let cfg = load_file(&path).unwrap_or_default();
    engine.set_input(cfg);
    eprintln!(
        "lingxi-server: 输入方案 {}，模糊音 {}（{}）",
        cfg.scheme.zh_name(),
        fuzzy_desc(cfg.fuzzy),
        path.display()
    );
    let local_asr_url = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| scan_local_asr_url(&t));
    let _ = WATCH.set(Mutex::new(Some(Watch {
        mtime: std::fs::metadata(&path).and_then(|m| m.modified()).ok(),
        last_poll: Instant::now(),
        path,
        voice_multiline: cfg.voice_multiline,
        voice_organize_depth: cfg.voice_organize_depth,
        voice_deep_min_chars: cfg.voice_deep_min_chars,
        voice_silence_stop_ms: cfg.voice_silence_stop_ms,
        voice_editor: cfg.voice_editor,
        voice_local_asr: cfg.voice_local_asr,
        voice_local_asr_url: local_asr_url,
    })));
}

/// 语音多行提交开关（voice_poll 臂经 Status 下发 addon；未 init 的进程恒 false）。
pub fn voice_multiline() -> bool {
    WATCH
        .get()
        .and_then(|s| s.lock().ok())
        .and_then(|g| g.as_ref().map(|w| w.voice_multiline))
        .unwrap_or(false)
}

/// A23 语音整理深度/阈值（voice 清理臂读取；未 init 的进程走缺省=自动/40）。
pub fn voice_organize_depth() -> OrganizeDepth {
    WATCH
        .get()
        .and_then(|s| s.lock().ok())
        .and_then(|g| g.as_ref().map(|w| w.voice_organize_depth))
        .unwrap_or_default()
}

pub fn voice_deep_min_chars() -> u32 {
    WATCH
        .get()
        .and_then(|s| s.lock().ok())
        .and_then(|g| g.as_ref().map(|w| w.voice_deep_min_chars))
        .unwrap_or(40)
}

/// 语音静音停档位（voice start 臂读取；env 显式设置优先由 voice.rs 处理；
/// 未 init 的进程回缺省 2000=win 同款，0=关）。
pub fn voice_silence_stop_ms() -> u64 {
    WATCH
        .get()
        .and_then(|s| s.lock().ok())
        .and_then(|g| g.as_ref().map(|w| w.voice_silence_stop_ms))
        .unwrap_or(2_000)
}

/// 语音编辑窗确认制开关（voice_poll 臂经 Status.editor 下发 addon；未 init
/// 恒 false=缺省直投，2026-12-24 主人拍板缺省反转）。
pub fn voice_editor() -> bool {
    WATCH
        .get()
        .and_then(|s| s.lock().ok())
        .and_then(|g| g.as_ref().map(|w| w.voice_editor))
        .unwrap_or(false)
}

/// 本地 ASR 开关（voice 转写/启用门读取；未 init 恒 true=缺省开）。
pub fn voice_local_asr() -> bool {
    WATCH
        .get()
        .and_then(|s| s.lock().ok())
        .and_then(|g| g.as_ref().map(|w| w.voice_local_asr))
        .unwrap_or(true)
}

/// 「语音本地端点」（voice 启用门读取；未 init/键缺失/空值 = None——
/// 调用方落 env 显式值。优先级 conf > env，见 voice.rs 装配处注释）。
pub fn voice_local_asr_url() -> Option<String> {
    WATCH
        .get()
        .and_then(|s| s.lock().ok())
        .and_then(|g| g.as_ref().and_then(|w| w.voice_local_asr_url.clone()))
}

/// Query 臂每次调用：300ms 节流 stat，mtime 变了重读 + set_input。
/// 未 init（WATCH 未装载或槽空）→ 空操作。
pub fn poll_global(engine: &lingxi_core::Engine) {
    let Some(slot) = WATCH.get() else { return };
    let Ok(mut guard) = slot.lock() else { return };
    let Some(w) = guard.as_mut() else { return };
    if w.last_poll.elapsed() < POLL_INTERVAL {
        return;
    }
    w.last_poll = Instant::now();
    let mtime = std::fs::metadata(&w.path).and_then(|m| m.modified()).ok();
    if mtime == w.mtime {
        return;
    }
    w.mtime = mtime;
    if let Some(cfg) = load_file(&w.path) {
        engine.set_input(cfg);
        w.voice_local_asr_url = std::fs::read_to_string(&w.path)
            .ok()
            .and_then(|t| scan_local_asr_url(&t));
        w.voice_multiline = cfg.voice_multiline;
        w.voice_organize_depth = cfg.voice_organize_depth;
        w.voice_deep_min_chars = cfg.voice_deep_min_chars;
        w.voice_silence_stop_ms = cfg.voice_silence_stop_ms;
        w.voice_editor = cfg.voice_editor;
        w.voice_local_asr = cfg.voice_local_asr;
        eprintln!(
            "lingxi-server: input.conf 变更 → 方案 {}，模糊音 {}，语音多行提交 {}",
            cfg.scheme.zh_name(),
            fuzzy_desc(cfg.fuzzy),
            cfg.voice_multiline as u8
        );
    }
}

fn fuzzy_desc(f: Fuzzy) -> String {
    if !f.on() {
        return "关".to_string();
    }
    if f == Fuzzy::all() {
        return "全部".to_string();
    }
    lingxi_core::fuzzy::GROUPS
        .iter()
        .filter(|(_, bit)| f.has(*bit))
        .map(|(n, _)| *n)
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scheme_and_fuzzy() {
        let (cfg, w) = parse("# 注释\n方案 = 小鹤\n模糊音 = zh-z, n-l\n");
        assert_eq!(cfg.scheme, Scheme::Flypy);
        assert!(cfg.fuzzy.on());
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("scheme = mspy\nfuzzy = all\n");
        assert_eq!(cfg.scheme, Scheme::Mspy);
        assert_eq!(cfg.fuzzy, Fuzzy::all());
        assert_eq!(w.len(), 0);
        // 缺省：全拼 + 关
        let (cfg, w) = parse("");
        assert_eq!(cfg.scheme, Scheme::QuanPin);
        assert!(!cfg.fuzzy.on());
        assert_eq!(w.len(), 0);
        // 未知值告警不致命
        let (cfg, w) = parse("方案 = 五笔\n");
        assert_eq!(cfg.scheme, Scheme::QuanPin);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn parses_organize_depth_and_threshold() {
        // 缺省 自动/40；三态与正整数阈值；坏值告警不致命
        let (cfg, w) = parse("");
        assert_eq!(cfg.voice_organize_depth, OrganizeDepth::Auto);
        assert_eq!(cfg.voice_deep_min_chars, 40);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("语音整理深度 = 深\n语音深整阈值 = 80\n");
        assert_eq!(cfg.voice_organize_depth, OrganizeDepth::Deep);
        assert_eq!(cfg.voice_deep_min_chars, 80);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("voice_organize_depth = light\n");
        assert_eq!(cfg.voice_organize_depth, OrganizeDepth::Light);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("语音整理深度 = 也许\n语音深整阈值 = 零\n");
        assert_eq!(cfg.voice_organize_depth, OrganizeDepth::Auto);
        assert_eq!(cfg.voice_deep_min_chars, 40);
        assert_eq!(w.len(), 2);
    }

    #[test]
    fn parses_assoc_dict_min_weight() {
        // A19 降噪：缺省 5 万档；正数可调（1 万=常弹口径）；坏值告警不致命
        let (cfg, w) = parse("");
        assert_eq!(cfg.assoc_dict_min_weight, 50_000.0);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("联想词库门槛 = 10000\n");
        assert_eq!(cfg.assoc_dict_min_weight, 10_000.0);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("assoc_dict_min_weight = 80000\n");
        assert_eq!(cfg.assoc_dict_min_weight, 80_000.0);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("联想词库门槛 = 万\n");
        assert_eq!(cfg.assoc_dict_min_weight, 50_000.0);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn parses_assoc_min_popup_len() {
        // A19 降噪二：缺省 2（单字不弹）；=1 恢复全弹；坏值告警不致命
        let (cfg, w) = parse("");
        assert_eq!(cfg.assoc_min_popup_len, 2);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("联想最短词长 = 3\n");
        assert_eq!(cfg.assoc_min_popup_len, 3);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("assoc_min_popup_len = 1\n");
        assert_eq!(cfg.assoc_min_popup_len, 1);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("联想最短词长 = 两\n");
        assert_eq!(cfg.assoc_min_popup_len, 2);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn parses_voice_alignment_keys() {
        // 2026-12-22 两端对齐三键：静音停毫秒（缺省 2000，0=关）、编辑窗
        // （2026-12-24 起缺省关=直投，1=开回确认制）、本地识别（缺省开）；
        // 坏值告警不致命（按缺省处理）
        let (cfg, w) = parse("");
        assert_eq!(cfg.voice_silence_stop_ms, 2_000);
        assert!(!cfg.voice_editor);
        assert!(cfg.voice_local_asr);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse(
            "语音静音停毫秒 = 0\n语音编辑窗 = 0\n语音本地识别 = 0\n",
        );
        assert_eq!(cfg.voice_silence_stop_ms, 0);
        assert!(!cfg.voice_editor);
        assert!(!cfg.voice_local_asr);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("voice_silence_stop_ms = 1500\nvoice_editor = off\nvoice_local_asr = false\n");
        assert_eq!(cfg.voice_silence_stop_ms, 1_500);
        assert!(!cfg.voice_editor);
        assert!(!cfg.voice_local_asr);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("语音静音停毫秒 = 两秒\n语音编辑窗 = 也许\n语音本地识别 = x\n");
        assert_eq!(cfg.voice_silence_stop_ms, 2_000);
        assert!(!cfg.voice_editor);
        assert!(cfg.voice_local_asr);
        assert_eq!(w.len(), 3);
        // 2026-12-24 缺省反转：显式 1/开 = 开回确认制
        let (cfg, w) = parse("语音编辑窗 = 1\n");
        assert!(cfg.voice_editor);
        assert_eq!(w.len(), 0);
    }

    #[test]
    fn load_file_missing_is_none() {
        assert!(load_file(Path::new("/definitely/missing/input.conf")).is_none());
    }

    #[test]
    fn parses_voice_multiline() {
        // 缺省开；显式 1/true/开 = 开；0/false/关 = 退回压平单行
        let (cfg, w) = parse("");
        assert!(cfg.voice_multiline);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("语音多行提交 = 1\n");
        assert!(cfg.voice_multiline);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("voice_multiline = 开\n");
        assert!(cfg.voice_multiline);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("语音多行提交 = 0\n");
        assert!(!cfg.voice_multiline);
        assert_eq!(w.len(), 0);
        let (cfg, w) = parse("voice_multiline = off\n");
        assert!(!cfg.voice_multiline);
        assert_eq!(w.len(), 0);
        // 未知值告警不致命（按缺省开处理）
        let (cfg, w) = parse("语音多行提交 = 也许\n");
        assert!(cfg.voice_multiline);
        assert_eq!(w.len(), 1);
    }    #[test]
    fn scan_local_asr_url_cases() {
        // 2026-12-24 端点字段化：中文键/英文别名/注释与空值忽略
        assert_eq!(
            scan_local_asr_url("语音本地端点 = http://127.0.0.1:9081\n"),
            Some("http://127.0.0.1:9081".to_string())
        );
        assert_eq!(
            scan_local_asr_url("voice_local_asr_url = http://127.0.0.1:19081\n"),
            Some("http://127.0.0.1:19081".to_string())
        );
        // 注释行/空值/缺键 → None
        assert_eq!(scan_local_asr_url("# 语音本地端点 = x\n"), None);
        assert_eq!(scan_local_asr_url("语音本地端点 =\n"), None);
        assert_eq!(scan_local_asr_url("方案 = 全拼\n"), None);
        // 首个非空命中
        assert_eq!(
            scan_local_asr_url("语音本地端点 =\n语音本地端点 = http://a\n"),
            Some("http://a".to_string())
        );
    }
}

