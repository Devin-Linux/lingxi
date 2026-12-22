//! 灵犀拼音引擎常驻服务：IPC 端点上提供 JSON IPC（SPEC-M2/M3/M4）。
//! unix = Unix socket，windows = 命名管道（同名行 JSON 协议，见 ipc.rs）。
//!
//! 由 fcitx5 addon 在 socket 缺失时自动拉起，也可手动运行：
//!   lingxi-server [--socket 路径]     常驻服务
//!   lingxi-server --version           打印部署/握手版本
//!   lingxi-server --check [--socket]  自检（词典加载 + M1 用例；--socket 连通核验）
//!   lingxi-server learn-clear        一键清空个人学习（隐私出口）
//!   lingxi-server learn-status       查看学习状态
//!   lingxi-server diagnose <拼音> [N] 候选诊断（§3.3：beam 路径分数/边构成）
//!   lingxi-server sync-merge <入> <出> 打字数据与外来目录幂等合并（双机同步）
//!
//! 2026-11 起同一端点还承载语音输入 op（voice_start/stop/poll/cancel）：
//! 录音/whisper ASR/LLM 整理全部在 server 侧异步完成，不阻塞 addon 按键路径。
//! voice_watch 是事件推送流（电平/实时转写/最终结果），供悬浮面板订阅。
//! unix 端点默认 $XDG_RUNTIME_DIR/lingxi.sock，windows 默认 \\.\pipe\lingxi。
//! 上屏打点记入状态目录 lingxi/commits.log（三列: 时间/input/文本，10MB 轮转），
//! 学习计数持久化在状态目录 lingxi/learned.dict.yaml（M4；2026-11-05 起 XDG）。
//! 历史注记：memory.jsonl（P2 用户记忆）/enhance.rs（LLM 续写）已于
//! 2026-11-28 随 ⇥ 续写撤除整链出清（FEATURES §4 A14）。
//! 连接保护：单行请求上限 1MiB（超长行回错并断开）、并发连接上限 64。

use lingxi_server::{input_conf, ipc, learn, llm_chain, local_llm, postfix, protocol, sync, voice};

use lingxi_core::config;
use std::io::{BufRead, BufReader, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// 单行请求上限 1MiB：正常请求（query/commit/voice_*）都在 1KB 量级；
/// 无换行的超长行按异常对端处理（回错并断开），不能让读端无限积累内存。
const MAX_LINE_BYTES: usize = 1024 * 1024;
/// 并发连接上限：本地单用户场景（addon 1–2 条 + 扩展 watch 长连接 1 条），
/// 64 已极宽裕；超限直接丢弃新连接（对端立即 EOF），防异常客户端刷连接。
const MAX_CONNS: usize = 64;

#[derive(Debug, PartialEq, Eq)]
enum LineRead {
    /// 读到一行（含 EOF 结尾的无换行半行，语义同 BufRead::read_line）
    Line,
    /// 对端关闭且没有半行内容
    Eof,
    /// 行超过上限（流已同步丢弃到行尾）
    TooLong,
}

/// read_line 的带上限版本：行（含换行）超过 cap 时丢弃到行尾并返回
/// TooLong；无效 UTF-8 与 read_line 一致返回 Err(InvalidData)。
fn read_line_capped<R: BufRead>(
    r: &mut R,
    out: &mut String,
    cap: usize,
) -> std::io::Result<LineRead> {
    out.clear();
    let mut raw: Vec<u8> = Vec::new();
    let mut too_long = false;
    let mut got_any = false;
    loop {
        let available = r.fill_buf()?;
        if available.is_empty() {
            break;
        }
        got_any = true;
        let take = match available.iter().position(|&b| b == b'\n') {
            Some(nl) => nl + 1,
            None => available.len(),
        };
        let has_nl = available[take - 1] == b'\n';
        if !too_long {
            raw.extend_from_slice(&available[..take]);
            if raw.len() > cap {
                too_long = true;
                raw.clear(); // 超限后不再积累，只把流同步到行尾
            }
        }
        r.consume(take);
        if has_nl {
            break;
        }
    }
    if !got_any {
        return Ok(LineRead::Eof);
    }
    if too_long {
        return Ok(LineRead::TooLong);
    }
    *out = String::from_utf8(raw)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.utf8_error()))?;
    Ok(LineRead::Line)
}

fn handle_conn(
    stream: ipc::Stream,
    engine: Arc<lingxi_core::Engine>,
    learner: Arc<learn::Learner>,
    local: Arc<local_llm::LocalLlm>,
    voice: Arc<voice::VoiceEngine>,
) {
    let peer = stream.peer_label();
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        match read_line_capped(&mut reader, &mut line, MAX_LINE_BYTES) {
            Ok(LineRead::Line) => {}
            Ok(LineRead::TooLong) => {
                let w = reader.get_mut();
                let _ = writeln!(w, r#"{{"ok":false,"error":"请求行超过 1MiB 上限"}}"#);
                let _ = w.flush();
                break;
            }
            Ok(LineRead::Eof) | Err(_) => break,
        }
        let line = line.trim_end_matches(['\n', '\r']);
        // voice_watch：语音事件推送流（悬浮面板）。接管本连接，由 server 主动
        // 逐行推送 JSON 事件直到客户端断开（30s 心跳探测）。
        if is_voice_watch(line) {
            stream_watch(reader, &voice);
            break;
        }
        // commit 的打点+学习在 protocol::handle 内完成（M4）：同步、µs 级换指针
        // + KB 级原子写，响应返回时下一次 query 已见新排名。
        let resp = protocol::handle_with_voice(line, &engine, &learner, &local, Some(&voice));
        let w = reader.get_mut();
        if writeln!(w, "{resp}").is_err() {
            break;
        }
        let _ = std::io::Write::flush(w);
    }
    if !peer.is_empty() {
        eprintln!("连接断开: {peer}");
    }
}

/// 识别 voice_watch 请求（在通用分发前拦截，进入事件推送循环）。
fn is_voice_watch(line: &str) -> bool {
    // 子串预过滤（P2 遗留项）：绝大多数请求不是 voice_watch，子串不中就免一次
    // 整行 JSON 解析（后续 handle_with_voice 还要再解析一次）。子串只是超集门槛，
    // 误中（如出现在别的字段）由下方解析与 op 比对兜住。
    if !line.contains("\"voice_watch\"") {
        return false;
    }
    serde_json::from_str::<serde_json::Value>(line)
        .ok()
        .and_then(|v| {
            v.get("op")
                .and_then(|o| o.as_str())
                .map(|s| s == "voice_watch")
        })
        .unwrap_or(false)
}

/// voice_watch 推送循环：注册 watcher 后逐行写事件；recv 30s 超时发心跳，
/// 写失败（对端断开）即注销退出。watch() 注册时已补发当前状态快照。
fn stream_watch(mut reader: BufReader<ipc::Stream>, voice: &Arc<voice::VoiceEngine>) {
    let (id, rx) = voice.watch();
    let w = reader.get_mut();
    loop {
        let line = match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(l) => l,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => r#"{"type":"ping"}"#.to_string(),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if writeln!(w, "{line}").is_err() {
            break;
        }
        let _ = w.flush();
    }
    voice.unwatch(id);
}

// ===== learn-clear / learn-status 与 memory-clear / memory-status 子命令 =====

/// 给运行中的 server 发单 op 指令。返回 None = server 不在线（走离线文件路径）。
fn learn_ipc(socket: &std::path::Path, op: &str) -> Option<serde_json::Value> {
    let mut s = ipc::Stream::connect(socket).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok();
    writeln!(s, r#"{{"op":"{op}"}}"#).ok()?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).ok()?;
    serde_json::from_str(&line).ok()
}

fn print_status(v: &serde_json::Value) {
    println!(
        "学习条目: {} 条（单条计数上限 {}）\n学习单元 LINGXI_LEARN_UNIT: {}\ncommits.log: {} 字节（学习打点 {} 行）",
        v["entries"], v["cap"], v["unit"], v["log_bytes"], v["log_learn_lines"]
    );
}

fn run_learn_subcommand(cmd: &str, socket: &std::path::Path) {
    let cfg = learn::Config::from_env();
    let online = learn_ipc(socket, if cmd == "learn-clear" { "learn_clear" } else { "learn_status" });
    match (cmd, online) {
        (_, Some(v)) if v["ok"] == true => {
            if cmd == "learn-clear" {
                println!("已清空 {} 条学习记录（内存+文件+打点行）", v["cleared"]);
            } else {
                print_status(&v);
            }
        }
        // server 在线但不认识 learn 指令（旧版二进制）——离线清文件会被内存
        // 计数写回，绝不能假装成功
        ("learn-clear", Some(v)) => {
            eprintln!("运行中的 server 不支持 learn_clear（{v}），请先重启 server 再执行");
            std::process::exit(1);
        }
        (_, Some(v)) => {
            eprintln!("运行中的 server 不支持 learn_status（{v}），请先重启 server 再执行");
            std::process::exit(1);
        }
        ("learn-clear", None) => {
            let n = learn::clear_offline(&cfg);
            println!("server 不在线，已离线清空 {n} 条学习记录（文件+打点行）");
        }
        ("learn-status", None) => {
            println!("server 不在线（以下为文件推导）：");
            print_status(&serde_json::to_value(learn::status_offline(&cfg)).unwrap());
        }
        (_, None) => unreachable!(),
    }
}

/// sync-merge 子命令: 打字学习数据（learned.dict.yaml）与外来目录幂等合并，
/// 合并结果导出到第二目录（scripts/sync-typing-data.sh 调度，
/// hub 路径知识留在 shell 层）。在线守卫：server 在跑时内存学习计数会把
/// 合并结果覆盖写回（learn-clear 离线路径同一红线），必须先停服。
/// 历史注记：memory.jsonl（P2 用户记忆）原在同步清单里，2026-11-28 随
/// ⇥ 续写撤除出清（FEATURES §4 A14）。
fn run_sync_merge(args: &[String]) {
    if args.len() != 2 {
        eprintln!("用法: lingxi-server sync-merge <外来目录> <导出目录>");
        std::process::exit(2);
    }
    let socket = ipc::default_path();
    // E2E 式隔离惯例：learned 路径被 LINGXI_LEARNED_PATH 覆盖时，
    // 合并打的是隔离文件（生产 server 的内存写不到），守卫让行
    let isolated = std::env::var_os("LINGXI_LEARNED_PATH").is_some();
    if !isolated && ipc::endpoint_alive(&socket) {
        eprintln!(
            "lingxi-server 在线，合并会被内存学习计数覆盖写回。请先停服: \
             pkill -x lingxi-server（下次输入时自动重拉加载合并后数据）"
        );
        std::process::exit(1);
    }
    let in_dir = std::path::Path::new(&args[0]);
    let out_dir = std::path::Path::new(&args[1]);
    let rep = match sync::run_sync_merge(in_dir, out_dir) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("合并失败: {e}");
            std::process::exit(1);
        }
    };
    if rep.learned_merged {
        println!(
            "学习: 新增 {} 条 / 更新 {} 条，共 {} 条（外来 {}）",
            rep.learned_added, rep.learned_updated, rep.learned_total, in_dir.display()
        );
    } else {
        println!("学习: 外来无数据，仅导出本地 {} 条", rep.learned_total);
    }
    println!("合并结果已导出: {}", out_dir.display());
}

/// §3.4 自检：`lingxi-server --check [--socket 路径]`（install.sh 收尾自动跑，
/// 也可手动排障）。
/// 离线段（硬门，失败退出码 1）：词典加载 + M1 验收用例首选逐一比对；
/// 学习文件只读播种（含条数展示，零副作用）。
/// `--socket` 段：对指定端点发 health——核验版本一致且词条数达标。
/// P0#3 事故形态（旧二进制只加载覆盖词库）在此现形：版本缺失/total 异常低。
fn run_check(args: &[String]) {
    let mut socket_probe: Option<std::path::PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--socket" if i + 1 < args.len() => {
                socket_probe = Some(ipc::canonical(std::path::Path::new(&args[i + 1])));
                i += 2;
            }
            other => {
                eprintln!("未知参数: {other}（用法: lingxi-server --check [--socket 路径]）");
                std::process::exit(2);
            }
        }
    }
    let mut failed = false;

    // 1) 词典加载（缺失/空词库直接失败）
    let (engine, load_ms) = match config::load_engine() {
        Ok(x) => x,
        Err(e) => {
            eprintln!("✗ 词典加载失败: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "✓ 词典 {} 条（{}，加载 {load_ms}ms）",
        engine.total(),
        config::dict_dir().display()
    );

    // 2) M1 验收用例（与 cargo test 同一用例表）
    let mut bad = 0usize;
    for (input, expect) in lingxi_core::M1_CASES {
        let top = engine
            .query(input, 5)
            .first()
            .map(|c| c.text.clone())
            .unwrap_or_default();
        if top != *expect {
            eprintln!("✗ 用例 {input}: 首选 {top:?} ≠ {expect:?}");
            bad += 1;
        }
    }
    if bad == 0 {
        println!("✓ M1 验收用例 {}/{} 全过", lingxi_core::M1_CASES.len(), lingxi_core::M1_CASES.len());
    } else {
        failed = true;
    }

    // 3) 个人学习文件（只读播种，展示条数；异常不阻塞自检）
    let learn_cfg = learn::Config::from_env();
    let learned_n = learn::seed_offline(&engine, &learn_cfg);
    println!(
        "✓ 学习文件 {}（{learned_n} 条，只读）",
        learn_cfg.learned_path.display()
    );

    // 4) 在线探针（--socket 给出时）
    if let Some(sock) = socket_probe {
        match health_probe(&sock) {
            Ok((version, total))
                if version == lingxi_server::VERSION && total >= MIN_DICT_ENTRIES =>
            {
                println!("✓ 在线 server 健康: 版本 {version}, 词条 {total}（{}）", sock.display());
            }
            Ok((version, total)) => {
                eprintln!(
                    "✗ 在线 server 异常（{}）: 版本 {:?}（期望 {:?}）, 词条 {total}——\
                     旧二进制残留或词典残缺，请重跑 scripts/install.sh",
                    sock.display(),
                    version,
                    lingxi_server::VERSION
                );
                failed = true;
            }
            Err(e) => {
                eprintln!("✗ 在线探针失败（{}）: {e}", sock.display());
                failed = true;
            }
        }
    }

    if failed {
        std::process::exit(1);
    }
    println!("自检通过");
}

/// 词典健康下限：真实词库 65 万+；只加载覆盖词库（P0#3 形态）约 20 条。
/// addon 侧（ipc_client）用同一阈值。
pub const MIN_DICT_ENTRIES: u64 = 10_000;

/// 对 socket 端点发 health，返回 (version, total)。应答 ok!=true 或解析失败
/// 均视为旧版/异常 server。
fn health_probe(socket: &std::path::Path) -> Result<(String, u64), String> {
    let v = learn_ipc(socket, "health").ok_or("连接失败或无应答（server 不在线）")?;
    if v["ok"] != serde_json::Value::Bool(true) {
        return Err(format!("应答异常: {v}（旧版 server 不认识 health op）"));
    }
    Ok((
        v["version"].as_str().unwrap_or("").to_string(),
        v["total"].as_u64().unwrap_or(0),
    ))
}

/// §3.3 诊断模式：`lingxi-server diagnose <拼音> [候选数]`。
/// 打印 beam 路径的层数/分数/单字边数/词边数/逐边权重，统计"单字拼出的低概率
/// 组合"来源（ROADMAP #8）。只读：学习覆盖层走 seed_offline（含衰减口径，
/// 不写盘）；质量过滤与生产 query 同口径（LINGXI_CAND_QUALITY=0 可对比）。
/// 层标记（候选不修剪，FEATURES A15）：词库 = 整串命中的单条词库/学习词
/// （永不被剪、排在前）；组合 = 多边拼凑/边打边出补全/cut 回退（惩罚与
/// 相对阈值只作用于此层）。质量关时不分层，恒为「组合」。
fn run_diagnose(args: &[String]) {
    let Some(input) = args.first() else {
        eprintln!("用法: lingxi-server diagnose <拼音> [候选数，默认 20]");
        std::process::exit(2);
    };
    let n: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(20).max(1);
    let (engine, load_ms) = match config::load_engine() {
        Ok(x) => x,
        Err(e) => {
            eprintln!("词库加载失败: {e}");
            std::process::exit(1);
        }
    };
    // R9: 诊断与生产同配置（input.conf 在则读——CLI 可直接实证双拼/模糊音；
    // --check 例外：M1 用例是全拼语义，恒走缺省全拼）
    if let Some(cfg) = input_conf::load_file(&input_conf::watch_path()) {
        engine.set_input(cfg);
    }
    let learn_cfg = learn::Config::from_env();
    let learned_n = learn::seed_offline(&engine, &learn_cfg);
    let q = engine.quality();
    // R9: 模糊音状态按 win 组开关口径打印（InputCfg 位标志）
    let fz = engine.input().fuzzy;
    eprintln!(
        "词库 {} 条（加载 {load_ms}ms）| 学习 {learned_n} 条（只读）| 质量 {} α={} T={} | 模糊 {}",
        engine.total(),
        if q.on { "开" } else { "关" },
        q.single_penalty,
        q.rel_threshold,
        if fz.on() {
            let groups: Vec<&str> = lingxi_core::fuzzy::GROUPS
                .iter()
                .filter(|(_, b)| fz.has(*b))
                .map(|(n, _)| *n)
                .collect();
            format!("开 {}", groups.join("/"))
        } else {
            "关".to_string()
        }
    );
    println!("input: {input}");
    for (i, p) in engine.diagnose_paths(input, n).iter().enumerate() {
        let edges = if p.edges.is_empty() {
            String::new()
        } else {
                format!(
                    "  [{}]",
                    p.edges
                        .iter()
                        .map(|e| format!(
                            "{}({:.0}{}{}{})",
                            e.word,
                            e.weight,
                            if e.partial { "*" } else { "" },
                            if e.learned { " 学" } else { "" },
                            if e.assoc { " 想" } else { "" },
                        ))
                        .collect::<Vec<_>>()
                        .join(" + ")
                )
        };
        // A17: 单联想边路径标「联想」层（detail 模式 edges 恒有值，生产无影响）
        let tier = if p.dict_tier {
            "词库"
        } else if p.edges.len() == 1 && p.edges.first().is_some_and(|e| e.assoc) {
            "联想"
        } else {
            "组合"
        };
        println!(
            "#{:<2} {} {:<12} score={:>9.3}  单字边={} 词边={}{edges}",
            i + 1,
            tier,
            p.text,
            p.score,
            p.n_single,
            p.n_words,
        );
    }
}

fn main() {
    let mut socket = ipc::default_path();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("--version") => {
            println!("lingxi-server {}", lingxi_server::VERSION);
            return;
        }
        Some("--check") => return run_check(&args[1..]),
        Some("learn-clear") => return run_learn_subcommand("learn-clear", &socket),
        Some("learn-status") => return run_learn_subcommand("learn-status", &socket),
        Some("diagnose") => return run_diagnose(&args[1..]),
        Some("sync-merge") => return run_sync_merge(&args[1..]),
        // 未知子命令防呆：落到守护进程分支会在在线时"退出 0"假成功、离线时
        // 加载全量词典空跑——宁可立刻报错（脚本误调旧二进制时现形）
        Some(cmd) if !cmd.starts_with('-') => {
            eprintln!("未知子命令: {cmd}（子命令见 USAGE.md；守护进程请不带参数启动）");
            std::process::exit(2);
        }
        _ => {}
    }
    if let Some(i) = args.iter().position(|a| a == "--socket") {
        if let Some(v) = args.get(i + 1) {
            socket = ipc::canonical(std::path::Path::new(v));
        }
    }

    let t0 = Instant::now();
    let (engine, load_ms) = match config::load_engine() {
        Ok(x) => x,
        Err(e) => {
            eprintln!("词库加载失败: {e}");
            std::process::exit(1);
        }
    };
    // R9: 输入配置（方案/模糊音）启动装配 + Query 臂热重载看门
    input_conf::init(&engine);
    let engine = Arc::new(engine);
    let learn_cfg = learn::Config::from_env();
    let learner = Arc::new(learn::Learner::new(engine.clone(), learn_cfg));
    eprintln!(
        "lingxi-server: 词库 {} 条, 加载 {}ms (总 {}ms), socket {}",
        engine.total(),
        load_ms,
        t0.elapsed().as_millis(),
        socket.display()
    );
    eprintln!(
        "lingxi-server: 个人学习 {} 条（unit {}）",
        learner.status().entries,
        learner.config().unit
    );
    // 云端端点提示（2026-11-05 吸收 win 侧"端点即配置"机制）：https 或带 key
    // 即走 curl 传输（https.rs），一行日志让配置生效肉眼可确认；curl 缺失时
    // 首个云端请求失败并静默降级（语音回退原文）。现役云端消费方只剩语音
    // 整理/ASR（Linux；⇥ 续写已于 2026-11-28 撤除，FEATURES §4 A14）。
    let voice_url = std::env::var("LINGXI_VOICE_LLM_URL")
        .or_else(|_| std::env::var("LINGXI_LLM_URL"))
        .unwrap_or_default();
    let voice_key = std::env::var("LINGXI_VOICE_LLM_API_KEY")
        .or_else(|_| std::env::var("LINGXI_LLM_API_KEY"))
        .unwrap_or_default();
    // 兜底链（llm_chain.rs）：文件有效 → 整链取代语音 env 端点；每次整理
    // 前现读，改文件保存即生效（此处只报启动时状态）。
    let chain_path = std::env::var_os("LINGXI_VOICE_LLM_CHAIN")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(voice::default_chain_path);
    let chain = llm_chain::load_file(&chain_path);
    let voice_cloud = chain.is_some()
        || voice_url.starts_with("https://")
        || !voice_key.is_empty();
    if voice_cloud {
        let voice_desc = match &chain {
            Some(list) => format!("兜底链 {} 个平台", list.len()),
            None => "云端单端点".to_string(),
        };
        eprintln!(
            "lingxi-server: 云端端点已配置（语音 {voice_desc}，https|key 走 curl 传输）"
        );
    }
    // A9（FEATURES §4）: 本地逐键级通道（候选重排）。配置 local-llm.conf
    // 缺省端点 :8080（llama.cpp 常驻自启）；LINGXI_LOCAL_AI=0 整体关闭。
    // llama.cpp 未启动时连接秒拒 → 3 败熔断 30s，通道零存在感。
    // （同轮带过的句尾联想 2026-11-22 主人判定鸡肋撤除。）
    let local_cfg = local_llm::Config::from_env();
    if local_cfg.disabled {
        eprintln!("lingxi-server: 本地逐键级通道已关闭（LINGXI_LOCAL_AI=0）");
    } else {
        eprintln!(
            "lingxi-server: 本地逐键级通道 conf={} 缺省端点={}（重排 {}ms）",
            local_cfg.chain_path.display(),
            local_cfg.url,
            local_cfg.rerank_timeout.as_millis(),
        );
    }
    let local = Arc::new(local_llm::LocalLlm::new(local_cfg));
    // 2026-11 语音输入：ASR 运行时缺失时 enabled=false，start 返回明确原因；
    // 不影响纯拼音路径，也不碰 llama-server（只发普通 HTTP 请求）。
    // S2: 拼音引导——语音整理 prompt 附转写文本逐字读音（词库字表反查，
    // 同音错字读音即真值）。LINGXI_VOICE_PY_GUIDE=0 关闭（prompt 旧版一致）。
    let voice_engine_for_pinyin = Arc::clone(&engine);
    // N3 先检后纠门（默认关）：=1 时从词库建词面集合，语音整理出口做
    // 同音纠错的"检"侧；"纠"侧走 LLM 兜底链，接受条件全过才用
    // （红线=绝不自作主张改错，见 postfix.rs 头注）。
    let postfix_checker = if std::env::var("LINGXI_VOICE_POST_FIX").is_ok_and(|v| v == "1") {
        let c = postfix::Checker::from_engine(&engine);
        eprintln!(
            "lingxi-server: 语音先检后纠门已开启（词面 {} 条）",
            c.words_len()
        );
        Some(Arc::new(c))
    } else {
        None
    };
    let voice = Arc::new(voice::VoiceEngine::with_helpers(
        voice::Config::from_env(),
        Some(Arc::new(move |t: &str| voice_engine_for_pinyin.annotate_pinyin(t))),
        postfix_checker,
    ));

    // P3-B2: 学习衰减定时器（每 24h；有衰减才写回）。独立线程，与 accept 循环
    // 互不阻塞；decay_tick 内部持学习锁，与 observe/clear 同一把锁串行化。
    {
        let learner = learner.clone();
        std::thread::Builder::new()
            .name("lingxi-decay".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(24 * 3600));
                learner.decay_tick();
            })
            .expect("启动衰减定时线程失败");
    }

    // 活着的 server 在跑则退出；unix 侧清理崩溃残留的 socket 文件
    // （windows 命名管道随进程消失，pre_bind 为空操作）
    if ipc::endpoint_alive(&socket) {
        eprintln!("已有 lingxi-server 在运行，退出。");
        return;
    }
    ipc::pre_bind(&socket);

    let listener = match ipc::Listener::bind(&socket) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("绑定 {} 失败: {e}", socket.display());
            std::process::exit(1);
        }
    };
    eprintln!("listening");

    // 并发连接上限：超限直接丢弃新连接（对端立即 EOF）。
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                if active.load(Ordering::Relaxed) >= MAX_CONNS {
                    eprintln!("lingxi-server: 并发连接达 {MAX_CONNS}，拒绝新连接");
                    continue;
                }
                let engine = engine.clone();
                let learner = learner.clone();
                let local = local.clone();
                let voice = voice.clone();
                let active = active.clone();
                active.fetch_add(1, Ordering::Relaxed);
                std::thread::spawn(move || {
                    handle_conn(s, engine, learner, local, voice);
                    active.fetch_sub(1, Ordering::Relaxed);
                });
            }
            Err(e) => eprintln!("accept 失败: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn capped_line_reads_lines_including_eof_tail() {
        let mut c = Cursor::new("ping\n{\"op\":\"query\"}\n尾行无换行".as_bytes().to_vec());
        let mut s = String::new();
        assert_eq!(read_line_capped(&mut c, &mut s, 1024).unwrap(), LineRead::Line);
        assert_eq!(s, "ping\n");
        assert_eq!(read_line_capped(&mut c, &mut s, 1024).unwrap(), LineRead::Line);
        assert_eq!(s, "{\"op\":\"query\"}\n");
        // EOF 结尾的半行同样交付（与 read_line 一致）
        assert_eq!(read_line_capped(&mut c, &mut s, 1024).unwrap(), LineRead::Line);
        assert_eq!(s, "尾行无换行");
        assert_eq!(read_line_capped(&mut c, &mut s, 1024).unwrap(), LineRead::Eof);
    }

    #[test]
    fn capped_line_rejects_oversize_and_resyncs() {
        let mut data = vec![b'x'; 50];
        data.extend_from_slice(b"\nnext\n");
        let mut c = Cursor::new(data);
        let mut s = String::new();
        assert_eq!(read_line_capped(&mut c, &mut s, 10).unwrap(), LineRead::TooLong);
        // 超限行已同步丢弃到行尾，后续行照常可读
        assert_eq!(read_line_capped(&mut c, &mut s, 10).unwrap(), LineRead::Line);
        assert_eq!(s, "next\n");
    }

    #[test]
    fn capped_line_oversize_without_newline_hits_cap() {
        let mut c = Cursor::new(vec![b'y'; 40]);
        let mut s = String::new();
        // 无换行的超长行：超过 cap 即判 TooLong（EOF 即行尾）
        assert_eq!(read_line_capped(&mut c, &mut s, 10).unwrap(), LineRead::TooLong);
        assert_eq!(read_line_capped(&mut c, &mut s, 10).unwrap(), LineRead::Eof);
    }

    #[test]
    fn capped_line_invalid_utf8_is_invalid_data() {
        let mut c = Cursor::new(vec![0xff, b'\n']);
        let mut s = String::new();
        let err = read_line_capped(&mut c, &mut s, 10).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    }
}

