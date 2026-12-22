//! IPC 协议（M3/M4 复用，SPEC-M2 定死，向后兼容扩展）。
//! 行分隔 JSON，每行一个 JSON 对象，'\n' 结尾。
//! 请求: {"op":"query","input":"nihao","limit":10,"context":"上文(可选,P0a)"}
//!       {"op":"commit","text":"你好","input":"nihao"}   ← input 为 M4 可选新增
//!       {"op":"commit","text":"你好","source":"voice"}  ← 语音上屏（不落盘）
//!       {"op":"ping"}
//!       {"op":"learn_clear"}                             ← M4 新增
//!       {"op":"learn_status"}                            ← M4 新增
//! 响应: {"ok":true,"candidates":[{"text":"你好","comment":null},...],"rerank":"off|pending|ready"}
//!       {"ok":true}
//!       {"ok":true,"cleared":3}                          ← learn_clear
//!       {"ok":true,"entries":3,"cap":30,"unit":100000.0,"log_bytes":..,"log_learn_lines":..}
//!       {"ok":false,"error":"..."}
//! query 的 context（P0a 会话上文，尾部 50 字）现役消费方 = A9 重排
//! （local_llm.rs：缓存键 + prompt「上下文」行，个性化语义同源）。
//! 历史注记：enhance 字段与续写槽（comment="续写"/"续写长"、顶层
//! ghost/ghost_long）、dictLimit（A5）、app（N4）已于 2026-11-28 随 ⇥ 续写
//! 撤除整链删除（主人实机判定鸡肋；定案见 FEATURES §4 A14 / CHANGELOG）。
//! 旧客户端发未知键/收未知字段均无感（serde skip + lxjson skip_value）。
//! commit 的 source 标记 voice（语音上屏，不落盘，2026-11-05 主人定案）/
//! voice-edit（语音改写上屏，同不落盘）。
//! 前缀候选（2026-11-26，逐字/分词确认）: query 请求带 `"partial":true` 时，
//! 响应在词库区首页（第 10 条）之后插入一段**前缀候选**——只覆盖输入前部
//! 若干音节的候选，带 `"partial":<消耗的原始输入字符数>`（其余候选无此键）。
//! 选中后前端不结束组合：已选文本固定、剩余拼音继续查询，全部选完按完整
//! (拼音, 文本) 一次 commit 进学习。**不传 = 不下发**（Linux addon 契约零
//! 感知——旧前端把前缀候选当整串候选选会丢掉剩余拼音）。
//! 候选不修剪（2026-12-03，FEATURES §2.1/A15）: 候选列表 = 词库层（整串命中
//! 的词库词，**全量、不受 limit 约束**）+ 组合层（≤ limit）+ 前缀块 + 单字
//! 溢出（首音节其余有字频的单字，同样带 partial 键，追加在列表末尾）。
//! `limit` 的语义 = 组合层上限；响应条数上限不再等于 limit，前端按列表实际
//! 长度分页（两端前端本就如此）。

use crate::learn::Learner;
use crate::local_llm::{LocalLlm, Status};
use crate::voice::VoiceEngine;
use lingxi_core::Engine;
use serde::Deserialize;
use serde_json::json;

/// 前缀候选块的插入位：词库区第 10 条之后（两侧前端首页均为 10 条——
/// 首页保持纯整串候选，空格/数字键语义不变；单字翻一页即达）。
const PREFIX_AT: usize = 10;

#[derive(Debug, Deserialize)]
#[serde(tag = "op")]
pub enum Request {
    #[serde(rename = "query")]
    Query {
        input: String,
        #[serde(default)]
        limit: Option<usize>,
        /// P0a（AI_PLAN §4）: 本会话最近已上屏文本（addon 侧知情，≤50 字）。
        /// 现役消费方 = A9 重排（同拼音不同上文给不同答案）。
        #[serde(default)]
        context: Option<String>,
        /// 前缀候选（2026-11-26，win 前端恒带 true）：声明本前端认得响应里的
        /// `partial` 候选。不传/False = 不下发，旧前端契约不变。
        #[serde(default)]
        partial: Option<bool>,
    },
    /// M4: input 可选（旧 addon 无此字段——学习需要配对信号，缺省只打点不学习）。
    #[serde(rename = "commit")]
    Commit {
        text: String,
        #[serde(default)]
        input: Option<String>,
        /// "voice" = 语音上屏（不落盘，2026-11-05 主人定案）；"voice-edit"
        /// = 语音改写上屏（同不落盘）；
        /// 缺省 + 无拼音 input = 也按语音处理（自用项目不做旧版 addon 兼容）。
        #[serde(default)]
        source: Option<String>,
    },
    #[serde(rename = "ping")]
    Ping,
    /// §3.4 握手：addon 首查后与候选长期为空时探测——旧版 server 不认识
    /// 此 op（应答 ok=false 且无 version 字段），据此识别旧二进制残留。
    #[serde(rename = "health")]
    Health,
    #[serde(rename = "learn_clear")]
    LearnClear,
    #[serde(rename = "learn_status")]
    LearnStatus,
    /// A18（2026-12-06）候选窗删词：删除一条学习条目（input+text 键口径同
    /// commit）。词库词无学习条目 → removed=false（core 只读，黑名单未立项）。
    #[serde(rename = "learn_remove")]
    LearnRemove { input: String, text: String },
    /// A18 候选窗置顶：learned 满次数热生效 + overrides 持久层写盘
    /// （override_write_target()，双文件合并加载个人文件优先）。
    #[serde(rename = "override_boost")]
    OverrideBoost { input: String, text: String },
    /// A19 四轮（2026-12-06）候选窗删个人联想对：Shift+数字 删「上一词→该词」
    /// 邻接边（内存表移除 + tombstone 落盘防 seed 挖回）。词库成组词条目
    /// 不在个人表 → removed=false（前端提示词库搭配不可删）。
    #[serde(rename = "assoc_remove")]
    AssocRemove { input: String, prev: String, next: String },
    /// 语音输入：开始/结束/轮询/取消。旧 addon 不会发这些 op。
    /// P4 第二批: voice_start 可带 mode="edit" + target（上一段上屏全文），
    /// 走语音编辑（按口述指令改写原文）；旧 addon 无字段 → 普通语音。
    #[serde(rename = "voice_start")]
    VoiceStart {
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        target: Option<String>,
    },
    #[serde(rename = "voice_stop")]
    VoiceStop,
    /// addon 轮询。target = 可选的当前焦点程序名（2026-12-22 编辑窗确认制：
    /// Confirming 态 server 收下更新页脚目标并广播 watch；其余态忽略）。
    #[serde(rename = "voice_poll")]
    VoicePoll {
        #[serde(default)]
        target: Option<String>,
    },
    #[serde(rename = "voice_cancel")]
    VoiceCancel,
    /// 编辑窗确认制（2026-12-22 Linux 对齐 win 12-21）：助手窗 Enter 回传
    /// 改后文本 → Confirming 转 Ready（addon 轮询取走上屏）。空文本=取消
    /// （server 侧防御，助手窗已在本地先判）。
    #[serde(rename = "voice_confirm")]
    VoiceConfirm { text: String },
    /// 语音事件推送流（悬浮面板）：电平/实时转写/最终结果。实际由 main.rs
    /// 在分发前拦截、接管连接逐行推送事件；这里只是协议层兜底声明。
    #[serde(rename = "voice_watch")]
    VoiceWatch,
    /// A19 句尾联想（2026-12-06）：已上屏词的下一个词。input=上屏时刻的
    /// 组合态拼音（同 commit 口径），text=上屏词。返回 {items:[{text,py}]}。
    #[serde(rename = "assoc_next")]
    AssocNext {
        input: String,
        text: String,
        /// A22（2026-12-06）：会话上文尾部 50 字（addon 附带；LLM 筛选 prompt
        /// 用，缺省空=无上文）。旧 addon 不带此字段（serde default）。
        #[serde(default)]
        context: Option<String>,
    },
    /// A21 V 模式（2026-12-06）：v 开头的数字/日期/时间/星期/算式快速输入
    /// （vrq→今天日期、v1984→中文数字、v3+4*2→计算）。input=组合 buffer
    /// 原文。纯本地规则（vmode::resolve），不走 engine beam。非法 V 串=
    /// 空候选（前端原样上屏兜底）。
    #[serde(rename = "vmode_query")]
    VmodeQuery { input: String },
}

/// 处理一行请求，返回一行响应 JSON（不带换行）。
/// query 无状态（M2）；commit 在此打点并喂学习器（M4，响应前完成）。
/// 语音 op 在无引擎时明确报“未启用”，不影响既有协议。
pub fn handle_with_voice(
    line: &str,
    engine: &Engine,
    learner: &Learner,
    local: &LocalLlm,
    voice: Option<&VoiceEngine>,
) -> String {
    let req: Request = match serde_json::from_str(line) {
        Ok(r) => r,
        Err(e) => {
            return json!({"ok": false, "error": format!("请求解析失败: {e}")}).to_string();
        }
    };
    match req {
        Request::Ping => json!({"ok": true}).to_string(),
        Request::Health => {
            // §3.4: addon 握手。total 为引擎词条数（P0#3 事故形态=旧二进制
            // 只加载覆盖词库，total 常年 <100）；learned 供诊断参考。
            json!({
                "ok": true,
                "version": crate::VERSION,
                "dict_dir": lingxi_core::config::dict_dir().display().to_string(),
                "total": engine.total(),
                "learned": learner.status().entries,
                "quality_on": engine.quality().on,
            })
            .to_string()
        }
        Request::LearnClear => {
            let cleared = learner.clear();
            json!({"ok": true, "cleared": cleared}).to_string()
        }
        Request::LearnRemove { input, text } => {
            let removed = learner.remove(&input, &text);
            json!({"ok": true, "removed": removed}).to_string()
        }
        Request::OverrideBoost { input, text } => match learner.boost(&input, &text) {
            Ok(created) => json!({"ok": true, "boosted": true, "created": created}).to_string(),
            Err(e) => json!({"ok": false, "error": e}).to_string(),
        },
        Request::AssocRemove { input, prev, next } => {
            // input=上一词拼音（canonical 归一连写键），prev/next=词文本
            let removed = match engine.canonical_input(&input) {
                Some(prev_joined) => learner.assoc_remove(&prev_joined, &prev, &next),
                None => false,
            };
            json!({"ok": true, "removed": removed}).to_string()
        }
        Request::Commit { text, input, source } => {
            // 2026-11-05 主人定案：语音文本不落盘——音频即用即删，文字也只过
            // 内存，审计日志跳过。voice/voice-edit 直接识别；无 source 的空
            // input 也按语音处理（自用项目，不做旧版 addon 兼容）。
            // 历史注记：source=ghost（续写上屏，两列审计行）已于 2026-11-28
            // 随续写撤除绝迹（FEATURES §4 A14）。
            let is_voice = input.as_deref().map_or(true, str::is_empty)
                && matches!(source.as_deref(), None | Some("voice") | Some("voice-edit"));
            if !is_voice {
                // M4: 打点（三列）+ 喂学习器（同步热生效）；无 input 只打两列
                // 审计行、不学习。学习在响应前完成（µs 级换指针），本连接的
                // 下一次 query 即见新排名。
                crate::learn::log_commit(learner.config(), input.as_deref(), &text);
            }
            if let Some(inp) = input.as_deref() {
                learner.observe(inp, &text);
            }
            json!({"ok": true}).to_string()
        }
        Request::VoiceStart { mode, target } => match voice {
            Some(v) => {
                // mode="edit" + target = 语音编辑（改写上一段上屏，P4 第二批）；
                // 其余（含缺省字段）= 普通语音听写。
                let r = if mode.as_deref() == Some("edit") {
                    v.start_edit(target.as_deref().unwrap_or(""))
                } else {
                    v.start()
                };
                match r {
                    // panel 随 start/stop 下发（A29）：addon 第一帧渲染前即
                    // 拿到面板在线标志，消掉等首拍 poll 的标志空窗
                    Ok(()) => json!({"ok": true, "state": "recording",
                                     "panel": v.panel_online()}).to_string(),
                    Err(e) => json!({"ok": false, "error": e}).to_string(),
                }
            }
            None => json!({"ok": false, "error": "语音输入未启用"}).to_string(),
        },
        Request::VoiceStop => match voice {
            Some(v) => match v.stop() {
                Ok(()) => json!({"ok": true, "state": "processing",
                                 "panel": v.panel_online()}).to_string(),
                Err(e) => json!({"ok": false, "error": e}).to_string(),
            },
            None => json!({"ok": false, "error": "语音输入未启用"}).to_string(),
        },
        Request::VoicePoll { target } => match voice {
            Some(v) => {
                // 多行提交/编辑窗开关随 poll 下发：先走一次 300ms 节流的重载
                // 检查，语音会话期间改 input.conf 也能热生效（与 Query 臂同机制）。
                crate::input_conf::poll_global(engine);
                let s = v.poll_with_target(target.as_deref());
                json!({
                    "ok": true,
                    "state": s.state,
                    "text": s.text,
                    "raw": s.raw,
                    "partial": s.partial,
                    "error": s.error,
                    "elapsed_ms": s.elapsed_ms,
                    "max_ms": s.max_ms,
                    "llm_used": s.llm_used,
                    "edit": s.edit,
                    "multiline_commit": s.multiline_commit,
                    // 编辑窗确认制开关（input.conf；addon 失焦存活判定用）
                    "editor": s.editor_commit,
                    // 录音块 RMS 电平 0..1（win 浮标音量条；三位小数够用）
                    "level": (s.level_rms * 1000.0).round() / 1000.0,
                    // 面板在线标志（A29，2026-12-23）：watch 订阅者非空——
                    // addon 据此把会话态 preedit 全让给胶囊（文本框零提示）
                    "panel": s.panel,
                })
                .to_string()
            }
            None => json!({"ok": false, "state": "idle", "error": "语音输入未启用"}).to_string(),
        },
        Request::VoiceCancel => match voice {
            Some(v) => {
                v.cancel();
                json!({"ok": true, "state": "idle"}).to_string()
            }
            None => json!({"ok": true, "state": "idle"}).to_string(),
        },
        Request::VoiceConfirm { text } => match voice {
            Some(v) => match v.confirm(&text) {
                Ok(()) => json!({"ok": true, "state": "ready"}).to_string(),
                Err(e) => json!({"ok": false, "error": e}).to_string(),
            },
            None => json!({"ok": false, "error": "语音输入未启用"}).to_string(),
        },
        Request::VoiceWatch => {
            // 事件流由 main.rs 在分发前拦截（见 main.rs stream_watch）；
            // 走到这里说明调用方绕过了连接层，返回提示即可。
            json!({"ok": true, "stream": true, "note": "voice_watch 由连接层接管"}).to_string()
        }
        Request::LearnStatus => {
            let s = learner.status();
            json!({
                "ok": true,
                "entries": s.entries,
                "cap": s.cap,
                "unit": s.unit,
                "log_bytes": s.log_bytes,
                "log_learn_lines": s.log_learn_lines,
            })
            .to_string()
        }
        Request::Query { input, limit, context, partial } => {
            if input.trim().is_empty() {
                return json!({"ok": true, "candidates": []}).to_string();
            }
            // R9: input.conf 热重载（300ms 节流 stat；未 init 的进程为空操作）
            crate::input_conf::poll_global(engine);
            // R9: prepare 一次，查询/重排共用——双拼下重排切分才与词库匹配
            // 路径一致（全拼下 flat 即 normalize 串）。
            let prep = engine.prepare(&input);
            if prep.flat.is_empty() {
                // 双拼严格语义：非法键组 → 空候选（前端回退原样提交）
                return json!({"ok": true, "candidates": []}).to_string();
            }
            let limit = limit.unwrap_or(10).clamp(1, 50);
            // 前缀候选块 + 单字溢出（候选不修剪）：只在请求方声明支持时计算与下发。
            // 2026-12-07 起词库层/组合层分开返回（A15 补强：词库命中在场时组合层
            // 垫到逐字块之后，见下）；不带 partial 的旧前端走合并版，逐项一致。
            let (dict, combos, prefix, overflow) = if partial == Some(true) {
                engine.query_parts(&prep, limit)
            } else {
                let merged = engine.query_prepared(&prep, limit);
                (merged, Vec::new(), Vec::new(), Vec::new())
            };
            let dict_len = dict.len();
            let mut cands: Vec<_> = dict
                .iter()
                .map(|c| json!({"text": c.text, "comment": c.comment}))
                .collect::<Vec<_>>();
            cands.extend(combos.iter().map(|c| json!({"text": c.text, "comment": c.comment})));
            // A9（FEATURES §4）: 本地逐键级重排状态推进（每次 query 都调——
            // 入队/缓存消费；锁内微秒级，LLM 在旁路工作线程）。
            let (rr_status, rr_pick) = local.on_query_rerank(
                &prep.flat,
                context.as_deref().unwrap_or(""),
                &cands
                    .iter()
                    .filter_map(|c| c.get("text").and_then(|t| t.as_str()))
                    .collect::<Vec<_>>(),
            );
            // A9 落位：把本地模型选中词提到第 2 位。第 1 位/空格永不参与：
            // 选中词已是词库首选时不动（空格上屏内容永远=词库首选），不在
            // 候选表（候选列表随学习漂移）时优雅跳过。数字键仍纯词库——
            // 重排只改顺序、不合成词条。
            if let Some(pick) = rr_pick {
                match cands.iter().position(|c| {
                    c.get("text").and_then(|t| t.as_str()) == Some(pick.as_str())
                }) {
                    Some(pos) if pos > 1 => {
                        cands.remove(pos);
                        cands.insert(1, json!({"text": pick, "comment": "AI↑"}));
                    }
                    Some(1) => {
                        cands[1]["comment"] = json!("AI↑");
                    }
                    _ => {}
                }
            }
            let rr = match rr_status {
                Status::Off => "off",
                Status::Pending => "pending",
                Status::Ready => "ready",
            };
            // 前缀候选块：插在词库区首页（第 10 条）之后。重排只动词库区
            // 下标，块在落定后再插——第 1 位与首页 10 条不受任何影响。
            // A15 补强（2026-12-07 主人拍板「暖水平不该出现」）：词库整串命中
            // 在场时组合层垫到块之后——真词在场，拼字组合（暖+水平 类）不上
            // 首页、翻页仍可达（不修剪）；词库层为空（partial 尾纯组合输入，
            // nuanshuip 类）保持旧布局逐项一致。rr 落位先于本重排，被提到
            // 前排的条目随词库区留在块前。
            if !prefix.is_empty() {
                let block: Vec<_> = prefix
                    .iter()
                    .map(|p| json!({"text": p.text, "comment": null, "partial": p.raw_len}))
                    .collect();
                if dict_len > 0 && cands.len() > dict_len {
                    let mut rest = cands.split_off(dict_len);
                    cands.extend(block);
                    cands.append(&mut rest);
                } else {
                    let at = cands.len().min(PREFIX_AT);
                    cands.splice(at..at, block);
                }
            }
            // 单字溢出（候选不修剪，FEATURES §2.1/A15）：首音节块里放不下的
            // 其余有字频单字，带同样的 partial 键追加在整个列表**末尾**——
            // 前 6 页与从前逐项一致，第 7 页起翻得到（从前这些字结构性不可达）。
            // 不带 partial=true 的请求不计算、不下发。
            if !overflow.is_empty() {
                cands.extend(
                    overflow
                        .iter()
                        .map(|p| json!({"text": p.text, "comment": null, "partial": p.raw_len})),
                );
            }
            // A20 中英混输（2026-12-06）：整串无任何中文候选（词库层/前缀块/
            // 溢出单字全空——拼音不可切分或全无命中）时英文接管：原文候选
            // 首位 + 词表前缀补全（rank 常用度序）。有中文候选的串永不掺英文
            // （"he"→和；"helo"/"hello" 拼音不可切分 → 英文）。词表缺失 =
            // 仅原文候选（打英文串原样上屏的最小可用行为）。
            if cands.is_empty() && crate::en_dict::is_plain_ascii_letters(&prep.flat) {
                // 首位放用户原文（保留大小写），词表补全按 ASCII 不区分大小写
                // 去重——否则 "Hello" 原文候选之后还会跟一条小写 "hello"
                // （2026-12-09 复核 P2）
                let mut en: Vec<serde_json::Value> =
                    vec![json!({"text": input, "comment": null})];
                for w in crate::en_dict::global().lookup(&prep.flat, limit - 1) {
                    if !w.eq_ignore_ascii_case(&input) {
                        en.push(json!({"text": w, "comment": null}));
                    }
                }
                cands.extend(en);
            }
            // A19 句尾联想开关标志：addon 缓存此键决定 commit 后是否查联想
            // 词（input.conf「句尾联想 =」热重载即生效，无需独立配置链）。
            json!({"ok": true, "candidates": cands, "rerank": rr,
                   "assoc_tail": engine.input().assoc_tail})
                .to_string()
        }
        Request::AssocNext { input, text, context } => {
            // A19 降噪二（2026-12-07，主人拍板「单字不弹」）：上屏词字数
            // 不足即不下发（items 空=addon 不弹窗）——打字流最高频 commit
            // 是单字（的/了/是），其联想是纯频率噪声；只拦弹窗，个人对
            // 挖掘/学习照常。conf「联想最短词长」缺省 2，写 1 = 全弹。
            if text.chars().count() < engine.input().assoc_min_popup_len as usize {
                return json!({"ok": true, "items": [], "filter": "off"}).to_string();
            }
            // A19 句尾联想（2026-12-06）：已上屏词的下一个词。两层合并成池，
            // 个人邻接对在前（主人常打的搭配优先，搜狗个人化同款精神），
            // 词库成组词补位；池上限 8（A22 筛选池），响应取前 3。
            let mut pool: Vec<serde_json::Value> = Vec::new();
            let prev_joined = engine.canonical_input(&input);
            // A19 降噪三（2026-12-07 主人实机「生日→快乐→的」「候选框→词」）：
            // 「单字不弹」延伸到候选侧——单字接续（词典成组词剩字「的」、
            // 前缀兄弟延伸剩字「词」）是纯噪声，候选文本同口径过
            // 「联想最短词长」门槛；个人对挖掘/删除照常（数据不受影响）。
            let min_cand = engine.input().assoc_min_popup_len as usize;
            if let Some(pj) = &prev_joined {
                for (t, p, _c) in learner.assoc_personal(pj, &text) {
                    if t.chars().count() < min_cand {
                        continue;
                    }
                    pool.push(json!({"text": t, "py": p}));
                }
            }
            // A19 十一轮（2026-12-07 主人拍板，Linux 六轮记档备选杠杆落地）：
            // 「仅个人搭配才弹」——词库成组词层不再独立触发联想窗，个人邻接对
            // （count≥2 挖掘）为空即不下发（items 空=addon 不弹窗）。词典剩字/
            // 前缀兄弟延伸类纯词库噪声整类消失；个人触发时词库层仍补位
            // （个人在前，候选收单字/源头跳过等门槛照过）。
            if pool.is_empty() {
                return json!({"ok": true, "items": [], "filter": "off"}).to_string();
            }
            // 词库成组词层过降噪门槛（A19 2026-12-07 conf「联想词库门槛」
            // 缺省 5 万；个人邻接对层不过门槛，恒在前）。源头=刚上屏词的
            // 条目跳过（A17 前缀选中 × A19 互斥，2026-12-07 主人实机：
            // xiankan 选中整句上屏后会把「庭前花开花落」当下一词发回）。
            if let Some(spaced) = learner.spaced_input(&input) {
                for (src, t, p, _s) in engine.assoc_after(
                    &spaced,
                    8,
                    engine.input().assoc_dict_min_weight,
                ) {
                    if src == text
                        || t.chars().count() < min_cand
                        || pool.iter().any(|x| x["text"] == t)
                    {
                        continue;
                    }
                    pool.push(json!({"text": t, "py": p}));
                }
            }
            pool.truncate(8);
            // A22 LLM 筛选臂（2026-12-06，input.conf「联想筛选」缺省关）：
            // :8080 在线时按会话上文从池里挑 3 个最衔接的（只挑不生成）。
            // off/pending → 数据序前 3（pending 由 addon 空闲续查）；
            // ready → 按筛选序重排前 3。
            let ctx = context.unwrap_or_default();
            let texts: Vec<&str> =
                pool.iter().map(|x| x["text"].as_str().unwrap_or("")).collect();
            let (filter, order) = if engine.input().assoc_llm_filter {
                let prev_key =
                    format!("{}#{}", prev_joined.as_deref().unwrap_or(""), text);
                local.on_assoc_filter(&prev_key, &text, &ctx, &texts)
            } else {
                (crate::local_llm::Status::Off, None)
            };
            let items: Vec<serde_json::Value> = match (&filter, order) {
                (crate::local_llm::Status::Ready, Some(ord)) => {
                    let mut out: Vec<serde_json::Value> = Vec::new();
                    for w in &ord {
                        if let Some(x) = pool.iter().find(|x| x["text"] == json!(w)) {
                            out.push(x.clone());
                        }
                    }
                    for x in &pool {
                        if out.len() >= 3 {
                            break;
                        }
                        if !out.iter().any(|o| o["text"] == x["text"]) {
                            out.push(x.clone());
                        }
                    }
                    out.truncate(3);
                    out
                }
                _ => pool.into_iter().take(3).collect(),
            };
            let filter = match filter {
                crate::local_llm::Status::Ready => "ready",
                crate::local_llm::Status::Pending => "pending",
                crate::local_llm::Status::Off => "off",
            };
            json!({"ok": true, "items": items, "filter": filter}).to_string()
        }
        Request::VmodeQuery { input } => {
            let items = crate::vmode::resolve(&input);
            json!({"ok": true, "items": items}).to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_llm::Config as LocalConfig;

    /// 测试便捷入口：无语音引擎、本地逐键级通道关闭的协议处理。
    fn handle(line: &str, engine: &Engine, learner: &Learner) -> String {
        let off_local = LocalLlm::new(LocalConfig::disabled());
        handle_with_voice(line, engine, learner, &off_local, None)
    }

    /// A19: assoc_next 两层合并——词库成组词可达；query 响应带 assoc_tail
    /// 开关标志（缺省关）。
    #[test]
    fn assoc_next_shape_and_query_carries_flag() {
        // 夹具词库无成组词（生日快乐在真实词库，core 单测已覆盖该路径）——
        // 此处断言协议形状：ok+items 数组 + query 响应带 assoc_tail 标志。
        let e = engine_arc();
        let learner = test_learner(&e);
        let r = handle(
            r#"{"op":"assoc_next","input":"shengri","text":"生日"}"#,
            &e, &learner,
        );
        assert!(r.contains("\"ok\":true") && r.contains("\"items\":[") || r.contains("items"), "{r}");
        let q = handle(r#"{"op":"query","input":"shijian","limit":5}"#, &e, &learner);
        assert!(
            q.contains("\"assoc_tail\":false"),
            "query 响应应带 assoc_tail 标志（缺省关）: {q}"
        );
        // A19 四轮: assoc_remove 形状（空表 removed=false，ok 恒真）
        let r = handle(
            r#"{"op":"assoc_remove","input":"da","prev":"打","next":"坐看天外云卷云舒"}"#,
            &e, &learner,
        );
        assert!(r.contains("\"ok\":true") && r.contains("\"removed\":false"), "{r}");
    }

    /// A19 降噪二（2026-12-07 主人拍板「单字不弹」）：单字上屏拒发
    /// （items 空=addon 不弹窗），挖掘数据不受影响（assoc_remove 仍认得边）。
    #[test]
    fn assoc_next_gates_single_char_popup() {
        let e = engine_arc();
        let learner = test_learner(&e);
        // 造个人对：打→坐看天外云卷云舒（主人实机脏对原型，单字 prev），
        // 相邻两轮 count=2 过收录线
        for (inp, txt) in [
            ("da", "打"), ("zuokantianwaiyunjuanyunshu", "坐看天外云卷云舒"),
            ("da", "打"), ("zuokantianwaiyunjuanyunshu", "坐看天外云卷云舒"),
        ] {
            handle(
                &format!(r#"{{"op":"commit","text":"{txt}","input":"{inp}"}}"#),
                &e, &learner,
            );
        }
        let r = handle(
            r#"{"op":"assoc_next","input":"da","text":"打"}"#,
            &e, &learner,
        );
        assert!(
            r.contains("\"items\":[]") && r.contains("\"filter\":\"off\""),
            "单字上屏应拒发（联想最短词长缺省 2）: {r}"
        );
        // 只拦弹窗不拦数据：assoc_remove 仍认得这条边（removed=true）
        let r = handle(
            r#"{"op":"assoc_remove","input":"da","prev":"打","next":"坐看天外云卷云舒"}"#,
            &e, &learner,
        );
        assert!(r.contains("\"removed\":true"), "单字对数据应照常在表: {r}");
    }

    /// A19 降噪三（2026-12-07 主人实机「生日→快乐→的」「候选框→词」）：
    /// 「单字不弹」延伸到候选侧——联想候选文本同过「联想最短词长」门槛，
    /// 单字接续（词典剩字「的」/ 前缀兄弟延伸剩字「词」）不再下发；
    /// 个人对挖掘/删除照常（数据面不受影响）。
    #[test]
    fn assoc_next_drops_single_char_candidates() {
        let e = engine_arc();
        let learner = test_learner(&e);
        // 造个人对：快乐→的 ×2（词典层「快乐的」剩「的」同形噪声）
        for _ in 0..2 {
            handle(r#"{"op":"commit","text":"快乐","input":"kuaile"}"#, &e, &learner);
            handle(r#"{"op":"commit","text":"的","input":"de"}"#, &e, &learner);
        }
        let r = handle(
            r#"{"op":"assoc_next","input":"kuaile","text":"快乐"}"#,
            &e, &learner,
        );
        assert!(
            r.contains("\"items\":[]") && r.contains("\"filter\":\"off\""),
            "单字候选（的）应被拦（联想最短词长缺省 2）: {r}"
        );
        // 只拦候选不拦数据：assoc_remove 仍认得这条边（removed=true）
        let r = handle(
            r#"{"op":"assoc_remove","input":"kuaile","prev":"快乐","next":"的"}"#,
            &e, &learner,
        );
        assert!(r.contains("\"removed\":true"), "单字候选对数据应照常在表: {r}");
    }

    /// A17 前缀选中 × A19 互斥（2026-12-07 主人实机「滞后」bug）：学习层
    /// 整句挂在全拼音键（Linux 同步来的），只打前缀选中上屏后，assoc_next
    /// 拿已打前缀查成组词会把刚上屏词自己拆出剩余部分发回（闲看庭前花开
    /// 花落→庭前花开花落）——源头=刚上屏词的条目必须跳过。
    /// （十一轮起词库层不独立弹窗，先种个人对把闸打开，互斥断言才走得到
    /// 词库层。）
    #[test]
    fn assoc_next_skips_self_remainder_after_prefix_commit() {
        let e = engine_arc();
        let learner = test_learner(&e);
        // 学习层造整句词条（全拼音键，与真实学习数据同形态）
        handle(
            r#"{"op":"commit","text":"闲看庭前花开花落","input":"xiankantingqianhuakaihualuo"}"#,
            &e, &learner,
        );
        // 种个人对开弹窗闸：句子按**前缀输入**提交（=实机 bug 场景，键落在
        // canonical(xiankan)），后邻快乐 ×2 过线
        for _ in 0..2 {
            handle(
                r#"{"op":"commit","text":"闲看庭前花开花落","input":"xiankan"}"#,
                &e, &learner,
            );
            handle(r#"{"op":"commit","text":"快乐","input":"kuaile"}"#, &e, &learner);
        }
        let r = handle(
            r#"{"op":"assoc_next","input":"xiankan","text":"闲看庭前花开花落"}"#,
            &e, &learner,
        );
        assert!(
            r.contains("\"ok\":true") && !r.contains("庭前花开花落"),
            "刚上屏词的剩余部分不得作为联想发回: {r}"
        );
        assert!(r.contains("快乐"), "个人对触发后应正常下发: {r}");
    }

    /// A19 十一轮（2026-12-07 主人拍板「仅个人搭配才弹」，Linux 六轮记档
    /// 备选杠杆落地）：词库成组词层不再独立触发联想窗——个人邻接对为空
    /// （含 count 不过线）即不下发，词库强搭配在场也静默；个人对过线后才
    /// 弹、词库层补位。
    #[test]
    fn assoc_next_requires_personal_pair() {
        let e = Arc::new(local_engine());
        let learner = test_learner(&e);
        // 无个人对：词库扩展（你好→你好呀）在场也不弹
        handle(r#"{"op":"commit","text":"你好","input":"nihao"}"#, &e, &learner);
        let r = handle(
            r#"{"op":"assoc_next","input":"nihao","text":"你好"}"#,
            &e, &learner,
        );
        assert!(
            r.contains("\"items\":[]"),
            "无个人对时词库层不得独立弹窗: {r}"
        );
        // 个人对过线（你好→你好呀 ×2）：弹，且个人词条目在前
        for _ in 0..2 {
            handle(r#"{"op":"commit","text":"你好","input":"nihao"}"#, &e, &learner);
            handle(r#"{"op":"commit","text":"你好呀","input":"nihaoya"}"#, &e, &learner);
        }
        let r = handle(
            r#"{"op":"assoc_next","input":"nihao","text":"你好"}"#,
            &e, &learner,
        );
        assert!(r.contains("你好呀"), "个人对过线后应弹: {r}");
    }

    /// A15 补强（2026-12-07 主人拍板「暖水平不该出现」）：词库整串真词命中
    /// 在场时组合层整体不装配——候选=真词+逐字块（+溢出），拼字组合不上
    /// 任何页；词库层为空的 partial 尾输入保持旧布局。
    #[test]
    fn query_demotes_combos_behind_block_when_dict_hit() {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut weight_sum = 0.0;
        for (w, p, wt) in [
            ("暖水瓶", "nuan shui ping", 1_525.0f64),
            ("水平", "shui ping", 701_164.0),
            ("暖", "nuan", 155_407.0),
            ("水", "shui", 1_817_943.0),
            ("平", "ping", 400_000.0),
        ] {
            let first = p.split(' ').next().unwrap();
            weight_sum += wt;
            by_first.entry(first).or_default().push(DictEntry::new(w, p, wt));
        }
        let dict = Dictionary { by_first, total: 5, weight_sum };
        let e = Arc::new(Engine::from_dict(dict));
        let learner = test_learner(&e);
        let r = handle(
            r#"{"op":"query","input":"nuanshuiping","limit":40,"partial":true}"#,
            &e, &learner,
        );
        let v: serde_json::Value = serde_json::from_str(&r).unwrap();
        let texts: Vec<String> = v["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["text"].as_str().unwrap_or("").to_string())
            .collect();
        assert!(!texts.contains(&"暖水平".to_string()), "拼字组合不得出现: {texts:?}");
        assert_eq!(texts[0], "暖水瓶", "真词首位: {texts:?}");
        assert!(texts.iter().any(|t| t == "暖"), "逐字块单字应跟在真词后: {texts:?}");
    }

    /// A9 测试便捷入口：带本地通道句柄（通常接 fake LLM）。
    fn handle_local(
        line: &str,
        engine: &Engine,
        learner: &Learner,
        local: &LocalLlm,
    ) -> String {
        handle_with_voice(line, engine, learner, local, None)
    }
    use crate::learn::{Config as LearnConfig, Learner};
    use lingxi_core::dict::{DictEntry, Dictionary};
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    fn engine() -> Engine {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut weight_sum = 0.0;
        for (w, p, wt) in [
            ("你好", "ni hao", 500_000.0f64),
            ("时间", "shi jian", 169_881.0),
            ("事件", "shi jian", 32_523.0),
            ("是", "shi", 1_799_848.0),
            ("及", "ji", 92_194.0),
            ("安", "an", 3_865.0),
        ] {
            let first = p.split(' ').next().unwrap();
            weight_sum += wt;
            by_first.entry(first).or_default().push(DictEntry::new(w, p, wt));
        }
        let dict = Dictionary { by_first, total: 6, weight_sum };
        Engine::from_dict(dict)
    }

    /// 十一轮闸门测试词库：你好 + 词库扩展「你好呀」（强权重，证明词库层
    /// 在场也只在个人对触发时补位）。
    fn local_engine() -> Engine {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut weight_sum = 0.0;
        for (w, p, wt) in [
            ("你好", "ni hao", 500_000.0f64),
            ("你好呀", "ni hao ya", 480_000.0),
        ] {
            let first = p.split(' ').next().unwrap();
            weight_sum += wt;
            by_first.entry(first).or_default().push(DictEntry::new(w, p, wt));
        }
        let dict = Dictionary { by_first, total: 2, weight_sum };
        Engine::from_dict(dict)
    }

    /// 覆盖 6 音节输入 jin tian tian qi hen hao 的小词库：
    /// 前三条词条给出词库首选"今天天气很好"，其余单字凑出 ≥10 条不同路径
    /// （截断规则测试用）。
    fn engine6() -> Engine {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut weight_sum = 0.0;
        let mut total = 0usize;
        for (w, p, wt) in [
            ("今天", "jin tian", 500_000.0f64),
            ("天气", "tian qi", 400_000.0),
            ("很好", "hen hao", 300_000.0),
            ("今", "jin", 200_000.0),
            ("津", "jin", 100_000.0),
            ("天", "tian", 180_000.0),
            ("田", "tian", 90_000.0),
            ("气", "qi", 80_000.0),
            ("七", "qi", 70_000.0),
            ("很", "hen", 60_000.0),
            ("好", "hao", 50_000.0),
            ("豪", "hao", 40_000.0),
        ] {
            let first = p.split(' ').next().unwrap();
            weight_sum += wt;
            by_first.entry(first).or_default().push(DictEntry::new(w, p, wt));
            total += 1;
        }
        let dict = Dictionary { by_first, total, weight_sum };
        Engine::from_dict(dict)
    }

    /// §3.4 握手: health 返回版本/词典目录/词条数/学习条数——addon 据此识别
    /// "旧二进制（响应无 version）/词典残缺（total 异常低）"并桌面通知。
    #[test]
    fn health_reports_version_dict_and_learned() {
        let e = Arc::new(engine());
        let learner = test_learner(&e);
        let r = handle(r#"{"op":"health"}"#, &e, &learner);
        let v: serde_json::Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["ok"], true, "{r}");
        assert_eq!(v["version"], crate::VERSION, "版本必须在场: {r}");
        assert_eq!(v["total"], 6, "词典词条数: {r}");
        assert!(v["dict_dir"].as_str().is_some_and(|s| !s.is_empty()), "{r}");
        assert!(v["learned"].is_u64(), "学习条数必须在场: {r}");
    }

    /// M4 测试学习器: 隔离的临时文件路径 + 与被测 engine 同一实例。
    fn test_learner(e: &Arc<Engine>) -> Learner {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lingxi-proto-{}-{}",
            std::process::id(),
            n
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = LearnConfig {
            learned_path: dir.join("learned.dict.yaml"),
            log_path: dir.join("commits.log"),
            unit: 100_000.0,
            max_log_bytes: 10 * 1024 * 1024,
            decay_days: 0, // 协议测试不受衰减影响
        };
        Learner::new(Arc::clone(e), cfg)
    }

    fn engine_arc() -> Arc<Engine> {
        Arc::new(engine())
    }

    #[test]
    fn voice_ops_without_engine_are_explicit_errors() {
        let e = engine_arc();
        let l = test_learner(&e);
        for (op, expect_state) in [("voice_start", ""), ("voice_stop", ""), ("voice_poll", "idle")] {
            let line = format!(r#"{{"op":"{op}"}}"#);
            let v: serde_json::Value = serde_json::from_str(&handle(&line, &e, &l)).unwrap();
            if op == "voice_poll" {
                assert_eq!(v["ok"], false);
                assert_eq!(v["state"], expect_state);
            } else {
                assert_eq!(v["ok"], false);
                assert!(v["error"].as_str().unwrap().contains("未启用"));
            }
        }
        let v: serde_json::Value =
            serde_json::from_str(&handle(r#"{"op":"voice_cancel"}"#, &e, &l)).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["state"], "idle");
    }

    #[test]
    fn voice_start_edit_params_parse() {
        // P4 第二批: mode/target 可选字段解析（无 voice 引擎 → 报未启用，
        // 但证明旧 addon 的无字段形式与新 addon 的带字段形式都能走到分发）。
        let e = engine_arc();
        let l = test_learner(&e);
        for line in [
            r#"{"op":"voice_start"}"#,
            r#"{"op":"voice_start","mode":"edit","target":"你好"}"#,
        ] {
            let v: serde_json::Value = serde_json::from_str(&handle(line, &e, &l)).unwrap();
            assert_eq!(v["ok"], false, "{line}");
            assert!(v["error"].as_str().unwrap().contains("未启用"), "{line}");
        }
    }

    #[test]
    fn voice_confirm_and_poll_target_params_parse() {
        // 2026-12-22 编辑窗确认制：voice_confirm（助手回传文本）与
        // voice_poll 的可选 target（页脚目标捎带）字段解析——无 voice 引擎
        // confirm 报未启用；poll 带不带 target 都能走到分发。
        let e = engine_arc();
        let l = test_learner(&e);
        let v: serde_json::Value = serde_json::from_str(
            &handle(r#"{"op":"voice_confirm","text":"确认文本"}"#, &e, &l),
        )
        .unwrap();
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap().contains("未启用"));
        for line in [
            r#"{"op":"voice_poll"}"#,
            r#"{"op":"voice_poll","target":"org.gnome.TextEditor"}"#,
        ] {
            let v: serde_json::Value = serde_json::from_str(&handle(line, &e, &l)).unwrap();
            assert_eq!(v["ok"], false, "{line}");
            assert_eq!(v["state"], "idle", "{line}");
        }
    }

    #[test]
    fn ping_and_error_shapes() {
        let e = engine_arc();
        let learner = test_learner(&e);
        assert_eq!(handle(r#"{"op":"ping"}"#, &e, &learner), r#"{"ok":true}"#);
        let r = handle("not json", &e, &learner);
        assert!(r.contains(r#""ok":false"#), "{r}");
    }

    #[test]
    fn query_shape_and_ranking() {
        let e = engine_arc();
        let learner = test_learner(&e);
        let r = handle(r#"{"op":"query","input":"shijian","limit":3}"#, &e, &learner);
        let v: serde_json::Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["rerank"], "off");
        let cands = v["candidates"].as_array().unwrap();
        assert_eq!(cands[0]["text"], "时间");
        assert_eq!(cands[1]["text"], "事件");
        assert_eq!(cands[0]["comment"], serde_json::Value::Null);
    }

    #[test]
    fn query_defaults_and_empty() {
        let e = engine_arc();
        let learner = test_learner(&e);
        let v: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"query","input":"nihao"}"#, &e, &learner,
        ))
        .unwrap();
        assert_eq!(v["candidates"].as_array().unwrap().len(), 1);
        let v: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"query","input":"   "}"#, &e, &learner,
        ))
        .unwrap();
        assert_eq!(v["candidates"].as_array().unwrap().len(), 0);
    }

    /// 前缀候选（逐字/分词确认，2026-11-26）：请求带 partial=true 时，前缀块
    /// 插在词库区第 10 条之后（首页逐项不变），每条带 partial=消耗的原始
    /// 字符数；不带该字段（Linux addon 契约）或显式 false = 不下发，响应里
    /// 不出现 partial 键、也没有单字候选。
    #[test]
    fn partial_flag_inserts_prefix_block_after_first_page() {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut weight_sum = 0.0f64;
        for (w, p, wt) in [
            ("猪", "zhu", 213_000.0),
            ("珠", "zhu", 95_000.0),
            ("朱", "zhu", 9_000.0),
            ("元", "yuan", 800_000.0),
            ("圆", "yuan", 400_000.0),
            ("原", "yuan", 100_000.0),
            ("张", "zhang", 7_000_000.0),
            ("璋", "zhang", 50_000.0),
            ("章", "zhang", 40_000.0),
            ("掌", "zhang", 30_000.0),
            ("朱元", "zhu yuan", 22_000.0),
        ] {
            let first = p.split(' ').next().unwrap();
            weight_sum += wt;
            by_first.entry(first).or_default().push(DictEntry::new(w, p, wt));
        }
        let e = Arc::new(Engine::from_dict(Dictionary { by_first, total: 11, weight_sum }));
        let learner = test_learner(&e);
        let plain: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"query","input":"zhuyuanzhang","limit":50}"#,
            &e, &learner,
        ))
        .unwrap();
        let base = plain["candidates"].as_array().unwrap();
        assert!(base.len() > 10, "夹具需有超过一页的整串候选: {base:?}");
        assert!(
            base.iter().all(|c| c.get("partial").is_none()
                && c["text"].as_str().unwrap().chars().count() == 3),
            "不带 partial：无 partial 键、无单字候选: {base:?}"
        );
        let with: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"query","input":"zhuyuanzhang","limit":50,"partial":true}"#,
            &e, &learner,
        ))
        .unwrap();
        let cands = with["candidates"].as_array().unwrap();
        // 首页 10 条逐项不变（空格/数字键语义不动）
        assert_eq!(&cands[..10], &base[..10], "首页必须与不下发时逐项一致");
        // 第 11 条起 = 前缀块：首音节单字按权重 + 其后的纯词前缀，带 raw 长度
        let block: Vec<(&str, u64)> = (10..14)
            .map(|i| (cands[i]["text"].as_str().unwrap(), cands[i]["partial"].as_u64().unwrap()))
            .collect();
        assert_eq!(block, vec![("猪", 3), ("珠", 3), ("朱", 3), ("朱元", 7)]);
        assert_eq!(cands[10]["comment"], serde_json::Value::Null, "前缀候选属词库区");
        // 块之后 = 原第 11 条起，顺序不变
        assert_eq!(cands[14..], base[10..]);
        // 显式 false = 不下发
        let off: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"query","input":"zhuyuanzhang","limit":50,"partial":false}"#,
            &e, &learner,
        ))
        .unwrap();
        assert_eq!(off["candidates"], plain["candidates"]);
    }

    /// 前缀块插位钉死：块起点恒为词库区首页末（第 10 条之后），首页逐项
    /// 不变、第 1 位不动（续写行带撤除后原 min(行带位, 10) 退化为恒 10）。
    #[test]
    fn partial_block_at_first_page_boundary() {
        let e = Arc::new(engine6());
        let learner = test_learner(&e);
        let line = r#"{"op":"query","input":"jintiantianqihenhao","limit":50,"partial":true}"#;
        let v: serde_json::Value = serde_json::from_str(&handle(line, &e, &learner)).unwrap();
        let cands = v["candidates"].as_array().unwrap();
        let is_partial = |c: &serde_json::Value| !c["partial"].is_null();
        let p_idx = cands.iter().position(is_partial).expect("应有前缀块");
        assert!(cands[..p_idx].iter().all(|c| !is_partial(c)), "块之前全是词库区行");
        assert_eq!(cands[p_idx]["partial"], 3, "首音节 jin 消耗 3 个字母: {cands:?}");
        assert_eq!(cands[0]["comment"], serde_json::Value::Null, "第 1 位恒词库");
        assert!(p_idx <= PREFIX_AT, "块插在词库区首页之后: p_idx={p_idx}");
        assert!(
            cands.iter().all(|c| c["comment"] == serde_json::Value::Null),
            "无 AI 行带（续写已撤除），全部候选 comment 恒空: {cands:?}"
        );
    }

    /// 候选不修剪（FEATURES §2.1/A15，2026-12-03）：单字溢出追加在整个列表
    /// **末尾**——前缀块、词库区原样不动（去掉带 partial 键的行后与不下发时
    /// 逐项一致）；溢出条带同样的 partial 键；不带 partial=true 不下发。
    #[test]
    fn overflow_appended_after_all_candidates() {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut weight_sum = 0.0f64;
        for (w, p, wt) in [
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
        ] {
            let first = p.split(' ').next().unwrap();
            weight_sum += wt;
            by_first.entry(first).or_default().push(DictEntry::new(w, p, wt));
        }
        let e = Arc::new(Engine::from_dict(Dictionary { by_first, total: 20, weight_sum }));
        let learner = test_learner(&e);
        let plain: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"query","input":"yisheng","limit":50}"#,
            &e, &learner,
        ))
        .unwrap();
        let base = plain["candidates"].as_array().unwrap();
        let text = |c: &serde_json::Value| c["text"].as_str().unwrap().to_string();
        let with: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"query","input":"yisheng","limit":50,"partial":true}"#,
            &e, &learner,
        ))
        .unwrap();
        let cands = with["candidates"].as_array().unwrap();
        let is_partial = |c: &serde_json::Value| c.get("partial").is_some();
        let whole: Vec<String> = cands.iter().filter(|c| !is_partial(c)).map(text).collect();
        assert_eq!(
            whole,
            base.iter().map(text).collect::<Vec<_>>(),
            "去掉前缀块与溢出后，词库区与不下发时逐项一致"
        );
        // 布局（A15 补强，2026-12-07）：词库区（医生/一生）→ 前缀块（首音节
        // 单字 10 条）→ 组合层 → 溢出（末尾）。块紧随词库区=词库整串命中
        // 在场时拼字组合不上首页。
        let first_partial = cands.iter().position(|c| is_partial(c)).unwrap();
        assert_eq!(first_partial, 2, "块紧随词库区（医生/一生）: {cands:?}");
        let block: Vec<(String, u64)> = cands[first_partial..first_partial + 10]
            .iter()
            .map(|c| (text(c), c["partial"].as_u64().unwrap()))
            .collect();
        assert_eq!(
            block,
            vec![
                ("一".into(), 2), ("以".into(), 2), ("已".into(), 2), ("意".into(), 2), ("衣".into(), 2),
                ("亿".into(), 2), ("易".into(), 2), ("依".into(), 2), ("义".into(), 2), ("异".into(), 2)
            ],
            "前缀块仍是首音节前一页 10 条"
        );
        let n = cands.len();
        let tail: Vec<(String, u64)> = (n - 6..n)
            .map(|i| (text(&cands[i]), cands[i]["partial"].as_u64().unwrap()))
            .collect();
        assert_eq!(
            tail,
            vec![
                ("疑".into(), 2), ("议".into(), 2), ("医".into(), 2),
                ("伊".into(), 2), ("移".into(), 2), ("忆".into(), 2)
            ],
            "溢出 = 块外其余有字频单字（字频 0 的 㐆 不在），接在列表末尾: {cands:?}"
        );
        assert!(
            cands[first_partial + 10..n - 6].iter().all(|c| !is_partial(c)),
            "块与溢出之间只有组合层（无 partial 键）: {cands:?}"
        );
        assert!(
            cands[..first_partial].iter().all(|c| !is_partial(c)),
            "词库区无 partial 键"
        );
        assert!(
            base.iter().all(|c| c.get("partial").is_none()),
            "不带 partial=true：响应无 partial 键（溢出也不下发）"
        );
    }

    /// 候选不修剪：误选学习把首位抬高后，弱词库词仍在候选里、且排在单字
    /// 拼凑组合之前（2026-12-03 多氟多 实况——从前差 0.82 nat 被相对阈值
    /// 截出池）。
    #[test]
    fn weak_dict_word_survives_learned_top() {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut weight_sum = 0.0f64;
        for (w, p, wt) in [
            ("多", "duo", 4_617_194.0),
            ("富多", "fu duo", 65_107.0),
            ("多福多", "duo fu duo", 100.0),
            ("多氟多", "duo fu duo", 1.0),
        ] {
            let first = p.split(' ').next().unwrap();
            weight_sum += wt;
            by_first.entry(first).or_default().push(DictEntry::new(w, p, wt));
        }
        let e = Arc::new(Engine::from_dict(Dictionary { by_first, total: 4, weight_sum }));
        let learner = test_learner(&e);
        let query = || -> Vec<String> {
            let v: serde_json::Value = serde_json::from_str(&handle(
                r#"{"op":"query","input":"duofuduo","limit":50,"partial":true}"#,
                &e, &learner,
            ))
            .unwrap();
            v["candidates"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| c.get("partial").is_none())
                .map(|c| c["text"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(
            query()[..2],
            ["多福多", "多氟多"],
            "词库词在前（真词命中在场，拼凑组合不装配=A15 补强）"
        );
        assert!(!query().contains(&"多富多".to_string()), "拼凑组合不上任何页");
        // 误选一次 多福多：+100000 钉死首位，多氟多 不得出池
        let v: serde_json::Value =
            serde_json::from_str(&handle(r#"{"op":"commit","text":"多福多","input":"duofuduo"}"#, &e, &learner))
                .unwrap();
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(query()[..2], ["多福多", "多氟多"]);
    }

    /// M4: commit 新旧两种形态都 ack（旧 addon 无 input 字段）。
    #[test]
    fn commit_ack() {
        let e = engine_arc();
        let learner = test_learner(&e);
        assert_eq!(
            handle(r#"{"op":"commit","text":"你好"}"#, &e, &learner),
            r#"{"ok":true}"#
        );
        assert_eq!(
            handle(r#"{"op":"commit","text":"你好","input":"nihao"}"#, &e, &learner),
            r#"{"ok":true}"#
        );
    }

    // ===== M4: 协议层接线 =====

    /// 验收#3 协议层钉子: commit 触发学习 → 下一次 query 立即反映新排名
    /// （同一进程内、无重启无轮询）。
    #[test]
    fn commit_learns_and_query_reflects() {
        let e = engine_arc();
        let learner = test_learner(&e);
        let q = |l: &Learner| {
            serde_json::from_str::<serde_json::Value>(&handle(
                r#"{"op":"query","input":"shijian","limit":5}"#,
                &e,
                l,
            ))
            .unwrap()
        };
        assert_eq!(q(&learner)["candidates"][0]["text"], "时间");
        for _ in 0..2 {
            let r = handle(r#"{"op":"commit","text":"实践","input":"shijian"}"#, &e, &learner);
            assert_eq!(r, r#"{"ok":true}"#);
        }
        assert_eq!(
            q(&learner)["candidates"][0]["text"],
            "实践",
            "commit×2 后首位变实践（13 781+2×100000 > 169 881）"
        );
        // 缺 input 的旧式 commit 不学习（不误学）
        handle(r#"{"op":"commit","text":"事件"}"#, &e, &learner);
        assert_eq!(q(&learner)["candidates"][0]["text"], "实践");
        assert_eq!(learner.status().entries, 1);
    }

    /// learn_clear / learn_status 响应形状与效果。
    #[test]
    fn learn_clear_and_status_ops() {
        let e = engine_arc();
        let learner = test_learner(&e);
        handle(r#"{"op":"commit","text":"实践","input":"shijian"}"#, &e, &learner);
        let v: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"learn_status"}"#, &e, &learner,
        ))
        .unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["entries"], 1);
        assert_eq!(v["cap"], 30);
        assert_eq!(v["unit"], 100_000.0);
        let v: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"learn_clear"}"#, &e, &learner,
        ))
        .unwrap();
        assert_eq!(v["cleared"], 1, "清掉 1 条");
        let v: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"query","input":"shijian","limit":5}"#, &e, &learner,
        ))
        .unwrap();
        assert_eq!(v["candidates"][0]["text"], "时间", "clear 后还原词库排名");
        assert!(!learner.config().learned_path.exists(), "学习文件已删");
    }

    // ===== A9 本地逐键级通道（rerank 字段；assoc op 已于 2026-11-22 撤除）=====

    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    /// 假本地 llama-server（local_llm.rs fake_llm 同款精简版）。
    fn fake_local(responses: Vec<String>) -> (String, Arc<AtomicUsize>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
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
                cnt.fetch_add(1, AtomicOrdering::SeqCst);
                let body = responses.get(i).cloned().unwrap_or_default();
                i = (i + 1).min(responses.len().saturating_sub(1));
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });
        (format!("http://{addr}"), count)
    }

    fn local_chat(content: &str) -> String {
        // 用 serde_json 构造：content 常含引号（如 {"best": 2}），手拼必炸
        serde_json::json!({"choices": [{"message": {"content": content}}]}).to_string()
    }

    /// yisi 小词库：真词典同码四词真实词频——意思断层首选，「一丝」远排
    /// （个性化重排的靶子：上文「露出一丝微笑」时被捞回）。
    fn engine_yisi() -> Engine {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut weight_sum = 0.0;
        for (w, p, wt) in [
            ("意思", "yi si", 500_314.0f64),
            ("一四", "yi si", 62_744.0),
            ("一丝", "yi si", 38_360.0),
            ("疑似", "yi si", 34_790.0),
        ] {
            let first = p.split(' ').next().unwrap();
            weight_sum += wt;
            by_first.entry(first).or_default().push(DictEntry::new(w, p, wt));
        }
        Engine::from_dict(Dictionary { by_first, total: 4, weight_sum })
    }

    fn live_local(url: &str) -> LocalLlm {
        LocalLlm::new(LocalConfig {
            chain_path: std::env::temp_dir().join(format!("lingxi-proto-no-local-{}", std::process::id())),
            url: url.to_string(),
            model: String::new(),
            api_key: String::new(),
            rerank_timeout: Duration::from_secs(2),
            min_candidates: 3,
            min_syllables: 2,
            disabled: false,
            breaker_open: Duration::from_millis(150),
            breaker_fails: 3,
        })
    }

    /// A9 主链路：首查 pending → 就绪后选中词提升到第 2 位（AI↑），
    /// 第 1 位（词库首选/空格位）原样不动。
    #[test]
    fn local_rerank_promotes_best_to_second() {
        let (url, _count) = fake_local(vec![local_chat(r#"{"best": 3}"#)]);
        let e = Arc::new(engine_yisi());
        let learner = test_learner(&e);
        let local = live_local(&url);
        let q = r#"{"op":"query","input":"yisi","context":"她脸上露出一丝微笑"}"#;
        let v: serde_json::Value = serde_json::from_str(
            &handle_local(q, &e, &learner, &local),
        )
        .unwrap();
        assert_eq!(v["rerank"], "pending", "首查应 pending: {v}");
        for _ in 0..100 {
            let v: serde_json::Value = serde_json::from_str(
                &handle_local(q, &e, &learner, &local),
            )
            .unwrap();
            if v["rerank"] == "ready" {
                let cands = v["candidates"].as_array().unwrap();
                assert_eq!(cands[0]["text"], "意思", "第 1 位/空格位永不参与: {v}");
                assert_eq!(cands[1]["text"], "一丝", "best=3 应提升到第 2 位: {v}");
                assert_eq!(cands[1]["comment"], "AI↑", "提升条目必须带 AI↑ 注记: {v}");
                assert_eq!(cands[2]["text"], "一四", "原第 2 位顺移到第 3 位");
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("100 次轮询内 rerank 未 ready");
    }

    /// 模型选中词=词库首选时不做任何移动（空格行为零变化）。
    #[test]
    fn local_rerank_first_choice_untouched() {
        let (url, _) = fake_local(vec![local_chat(r#"{"best": 1}"#)]);
        let e = Arc::new(engine_yisi());
        let learner = test_learner(&e);
        let local = live_local(&url);
        let q = r#"{"op":"query","input":"yisi"}"#;
        for _ in 0..100 {
            let v: serde_json::Value = serde_json::from_str(
                &handle_local(q, &e, &learner, &local),
            )
            .unwrap();
            if v["rerank"] == "ready" {
                let cands = v["candidates"].as_array().unwrap();
                assert_eq!(cands[0]["text"], "意思");
                assert_eq!(cands[1]["text"], "一四", "无提升时保持词典原序");
                assert!(cands.iter().all(|c| c["comment"] != "AI↑"), "不应出现 AI↑ 注记");
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("未 ready");
    }

    /// 关闭通道（disabled）：rerank 字段恒 off，响应结构不受影响。
    #[test]
    fn local_rerank_disabled_field_off() {
        let e = Arc::new(engine_yisi());
        let learner = test_learner(&e);
        let v: serde_json::Value = serde_json::from_str(&handle(
            r#"{"op":"query","input":"yisi"}"#, &e, &learner,
        ))
        .unwrap();
        assert_eq!(v["rerank"], "off");
        assert!(v["candidates"].as_array().unwrap().len() >= 3);
    }

    /// 已撤除的 op 必须回落 ok:false（未知 op 统一语义，前端零感知）。
    /// assoc（2026-11-22）与 memory_clear/status（2026-11-28，续写撤除连带）
    /// 都走这一语义。
    #[test]
    fn removed_ops_return_ok_false() {
        let e = Arc::new(engine_yisi());
        let learner = test_learner(&e);
        for line in [
            r#"{"op":"assoc","context":"一段足够长的上文"}"#,
            r#"{"op":"memory_clear"}"#,
            r#"{"op":"memory_status"}"#,
        ] {
            let v: serde_json::Value =
                serde_json::from_str(&handle(line, &e, &learner)).unwrap();
            assert_eq!(v["ok"], false, "{line}");
        }
    }
}
