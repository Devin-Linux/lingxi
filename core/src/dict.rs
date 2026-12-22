use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Instant;

/// 一条词库记录。
/// word/py 借用自词库文件内容（load_dir 将其 Box::leak 常驻进程），
/// 引擎按进程单例加载，换来零拷贝解析；若未来需要运行期换词库需改为持有 String。
#[derive(Clone)]
pub struct DictEntry {
    pub word: &'static str,
    /// 空格分隔的标准音节串（小写、v=ü），如 "shi jian"
    pub py: &'static str,
    /// 去空格的整体拼音（"shijian"）——match_span 快速否决用，
    /// 一次前缀比较替代逐音节扫描（"shi" 等高频音节词桶上万条，扫描是热点）
    pub py_joined: String,
    pub weight: f64,
    /// ln(weight + 1)，加载期预计算，查询期不再求对数
    pub score: f64,
    /// 音节个数
    pub n_syl: usize,
    /// 末音节字节数（部分匹配边界判定用）
    pub last_syl_len: usize,
}

impl DictEntry {
    pub fn new(word: &'static str, py: &'static str, weight: f64) -> DictEntry {
        let score = (weight + 1.0).ln();
        let mut n_syl = 0usize;
        let mut last_syl_len = 0usize;
        for s in py.split(' ') {
            last_syl_len = s.len();
            n_syl += 1;
        }
        let py_joined = if py.contains(' ') { py.replace(' ', "") } else { py.to_string() };
        DictEntry { word, py, py_joined, weight, score, n_syl, last_syl_len }
    }
}

/// 词库：按首音节索引。
pub struct Dictionary {
    pub by_first: HashMap<&'static str, Vec<DictEntry>>,
    pub total: usize,
    /// 全部词条权重之和（语料规模）。打分分母必须用词频总和而非条目数：
    /// 权重是语料计数（如 是=1799848），远超条目总数（657k），
    /// 除以条目数会得到大于 1 的"概率"，高频单字组合就会压过词语。
    pub weight_sum: f64,
}

impl Dictionary {
    /// 按 file_order 顺序加载 Rime dict.yaml。
    /// - 条目为绝对路径时直接读取（项目级覆盖词库），否则相对 dir；
    /// - 不存在的文件跳过（便于挂接可选的覆盖词库）；
    /// - 各文件并行解析，之后按给定顺序合并，保证"先加载者优先"：
    ///   同 (词, 音节) 只保留排序靠前文件中的条目。
    /// 返回 (词库, 总耗时毫秒)。
    pub fn load_dir<P: AsRef<Path>>(
        dir: P,
        file_order: &[&str],
    ) -> Result<(Dictionary, u128), String> {
        let start = Instant::now();
        let dir = dir.as_ref();

        let parsed: Vec<Result<(HashMap<&'static str, Vec<DictEntry>>, usize), String>> =
            thread::scope(|scope| {
                let handles: Vec<_> = file_order
                    .iter()
                    .map(|fname| {
                    // 绝对路径直接读取（项目级覆盖词库）；is_absolute 跨平台
                    // （win 盘符路径 C:\... 不以 / 开头，starts_with('/') 会把
                    // 它错拼进 cn_dicts 下——2026-11 双机同步轮修正）
                    let path = if std::path::Path::new(*fname).is_absolute() {
                        std::path::PathBuf::from(*fname)
                    } else {
                        dir.join(fname)
                    };
                        scope.spawn(move || {
                            if !path.exists() {
                                return Ok((HashMap::new(), 0usize));
                            }
                            let content = fs::read_to_string(&path).map_err(|e| {
                                format!("读取词库失败 {}: {}", path.display(), e)
                            })?;
                            // 泄漏整份文件内容，条目借用其中的切片（见 DictEntry 注释）
                            let content: &'static str = Box::leak(content.into_boxed_str());
                            let mut by_first = HashMap::new();
                            let mut total = 0usize;
                            Self::parse(content, &mut by_first, &mut total);
                            Ok((by_first, total))
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().map_err(|_| "词库解析线程 panic".to_string())?)
                    .collect()
            });

        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut seen: HashSet<(&'static str, &'static str)> = HashSet::new();
        seen.reserve(700_000);
        let mut total = 0usize;
        let mut weight_sum = 0.0f64;
        // 合并按 file_order 顺序（parsed 与 file_order 一一对应）
        for r in parsed {
            let (file_map, _) = r?;
            for (syl, entries) in file_map {
                let bucket = by_first.entry(syl).or_default();
                for e in entries {
                    if seen.insert((e.word, e.py)) {
                        weight_sum += e.weight;
                        bucket.push(e);
                        total += 1;
                    }
                }
            }
        }
        Ok((Dictionary { by_first, total, weight_sum }, start.elapsed().as_millis()))
    }

    fn parse(
        content: &'static str,
        by_first: &mut HashMap<&'static str, Vec<DictEntry>>,
        total: &mut usize,
    ) {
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
            let (Some(word), Some(py), Some(weight)) =
                (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if word.is_empty() || py.is_empty() {
                continue;
            }
            let Ok(weight) = weight.trim().parse::<f64>() else {
                continue;
            };
            // NaN/±inf/负数会污染 weight_sum 与排序比较（NaN 参与排序顺序不定）
            if !weight.is_finite() || weight < 0.0 {
                continue;
            }
            let py = norm_py(py);
            let first = py.split(' ').next().unwrap_or(py);
            by_first.entry(first).or_default().push(DictEntry::new(word, py, weight));
            *total += 1;
        }
    }

    /// 匹配 norm[pos..] 开头的词（精确模式便捷入口：无墙、无模糊）。
    /// - 各音节精确匹配；中间音节边界必须落在合法切分点（segs[end]=true）；
    /// - 仅当该音节是词的末音节且消耗到串尾时，允许前缀匹配（边打边出场景）。
    /// 返回 (词形, ln(权重+1), 消耗字节数, 音节数, 是否部分匹配)。
    /// 消耗字节数是相对 pos 的长度，不是绝对结束位置——beam 侧直接
    /// pos + 消耗数 前进。部分匹配标志供 §3.3 诊断输出标注。
    pub fn match_span(
        &self,
        norm: &str,
        pos: usize,
        segs: &[bool],
    ) -> Vec<(&'static str, f64, usize, usize, bool)> {
        self.match_span_ctx(
            norm,
            pos,
            &MatchCtx {
                segs,
                syl_at: &[],
                walls: &[],
                fuzzy: crate::fuzzy::Fuzzy::off(),
            },
        )
    }

    /// R9 全量入口：撇号墙 + 模糊音。`ctx.syl_at` 为空切片时按需退化为
    /// 1..=6 线性扫描（测试/冷路径）；beam 侧恒携带预建索引。
    pub fn match_span_ctx(
        &self,
        norm: &str,
        pos: usize,
        ctx: &MatchCtx,
    ) -> Vec<(&'static str, f64, usize, usize, bool)> {
        let mut out = Vec::new();
        let rest = &norm[pos..];
        let fuzzy = ctx.fuzzy;
        // 首音节桶：精确 + 模糊变体（fuzzy 关闭时变体集合 = 自身）
        let try_bucket = |v: &str, out: &mut Vec<(&'static str, f64, usize, usize, bool)>| {
            let Some(entries) = self.by_first.get(v) else { return };
            for e in entries {
                if let Some((consumed, partial)) =
                    match_entry(e.py, &e.py_joined, e.n_syl, e.last_syl_len, norm, pos, ctx)
                {
                    out.push((e.word, e.score, consumed, e.n_syl, partial));
                }
            }
        };
        if ctx.syl_at.is_empty() {
            for l in 1..=6.min(rest.len()) {
                if !rest.is_char_boundary(l) {
                    continue;
                }
                let syl = &rest[..l];
                if wall_inside(ctx.walls, pos, pos + l) {
                    continue;
                }
                if fuzzy.on() {
                    fuzzy.for_variants(syl, &mut |v| try_bucket(v, &mut out));
                } else if crate::syllables::is_syllable(syl) {
                    try_bucket(syl, &mut out);
                }
            }
        } else {
            for &l in ctx.syl_at.get(pos).into_iter().flatten() {
                let syl = &rest[..l as usize];
                if wall_inside(ctx.walls, pos, pos + l as usize) {
                    continue;
                }
                if fuzzy.on() {
                    fuzzy.for_variants(syl, &mut |v| try_bucket(v, &mut out));
                } else {
                    try_bucket(syl, &mut out);
                }
            }
        }
        // 末尾不完整音节（边打边出）：rest 不是合法音节但仍是某音节的前缀时，
        // 用该前缀匹配以这些音节开头的单字词（SPEC: zhongg → zhong + g*）。
        // 墙不得含在 (pos, len) 内——单音节边不许跨墙。
        if !rest.is_empty()
            && !crate::syllables::is_syllable(rest)
            && !wall_inside(ctx.walls, pos, norm.len())
        {
            for s in crate::syllables::syllables_with_prefix(rest) {
                let Some(entries) = self.by_first.get(s) else { continue };
                for e in entries {
                    if e.n_syl == 1 {
                        out.push((e.word, e.score, rest.len(), 1, true));
                    }
                }
            }
        }
        out
    }
}

/// 匹配上下文（R9）：切分点 + 每位音节长度索引 + 撇号墙 + 模糊音。
pub struct MatchCtx<'a> {
    /// segs[i]=true：norm[..i] 可被完整音节覆盖（切分点）
    pub segs: &'a [bool],
    /// syl_at[i] = 自字节位 i 起头的合法音节长度（升序，1..=6）。
    /// 空切片 = 未预建（match_span 测试入口走线性扫描）。
    pub syl_at: &'a [Vec<u8>],
    /// 撇号强制切分点（升序，坐标同 norm）；音节边不得把它们含在内部
    pub walls: &'a [usize],
    pub fuzzy: crate::fuzzy::Fuzzy,
}

/// (a,b) 开区间内是否有墙——墙只许落在音节边界上。
fn wall_inside(walls: &[usize], a: usize, b: usize) -> bool {
    walls.iter().any(|&w| w > a && w < b)
}

/// wall_inside 的 crate 内别名（engine::learned_edges 复用）。
pub(crate) fn wall_in(walls: &[usize], a: usize, b: usize) -> bool {
    wall_inside(walls, a, b)
}

/// 逐音节走查一条词条与输入 norm[pos..] 的匹配（match_span / learned_edges
/// 共用）。返回 Some((消耗字节数, 是否末音节前缀部分匹配))。
/// - 精确模式：py_joined 快速否决（热路径 O(1) memcmp）+ 原走查语义；
/// - 模糊模式：无整体前缀否决可用（首音节已由桶查找把关），逐音节
///   `syl_eq` 等价匹配；输入侧候选音节长度取自 ctx.syl_at[idx]（无
///   is_syllable 线性扫描——高频音节词桶上万条，逐条扫描不可负担）；
/// - 墙：被消耗的任何输入区间内部不得含墙（墙必须落在音节边界）；
/// - 部分匹配仅末音节；过冲规则（3+ 音节词末音节 ≥2 输入字节）在走查内
///   按实际输入消耗判定（模糊模式下前部音节消耗≠词典字节长，不能沿用
///   py_joined 长度差公式）。
pub(crate) fn match_entry(
    py: &str,
    py_joined: &str,
    n_syl: usize,
    last_syl_len: usize,
    norm: &str,
    pos: usize,
    ctx: &MatchCtx,
) -> Option<(usize, bool)> {
    let fuzzy = ctx.fuzzy;
    if !fuzzy.on() {
        // —— 精确模式（原语义逐字保留 + 墙检查）——
        let rest = &norm[pos..];
        let full = rest.starts_with(py_joined);
        let typed_last = (rest.len() + last_syl_len).saturating_sub(py_joined.len());
        let partial = rest.len() < py_joined.len()
            && py_joined.starts_with(rest)
            && typed_last >= 1
            && (n_syl < 3 || typed_last >= 2);
        if !full && !partial {
            return None;
        }
        let mut idx = pos;
        for (i, s) in py.split(' ').enumerate() {
            let tail = &norm[idx..];
            if tail.starts_with(s) {
                if wall_inside(ctx.walls, idx, idx + s.len()) {
                    return None;
                }
                idx += s.len();
                // 中间边界必须是完整切分点
                if i + 1 < n_syl && (idx >= norm.len() || !ctx.segs[idx]) {
                    return None;
                }
            } else if i + 1 == n_syl && !tail.is_empty() && s.starts_with(tail) {
                // 末音节为串尾前缀（不完整输入）
                if wall_inside(ctx.walls, idx, norm.len()) {
                    return None;
                }
                return Some((norm.len() - pos, true));
            } else {
                return None;
            }
        }
        return Some((idx - pos, false));
    }
    // —— 模糊模式 ——
    let mut idx = pos;
    for (i, s) in py.split(' ').enumerate() {
        let tail = &norm[idx..];
        // 贪心快路径只许落在音节边界：吃掉 s 后必须恰好耗尽或仍能起音节，
        // 否则让位给下方 syl_at 全音节模糊匹配。旧代码无此守卫，an-ang 开时
        // tail="shang" 对词音节 shan 会吃 4 字节留孤儿 "g"，整音节等价匹配
        // （shang≡shan，耗 5）永不可达。
        let next = idx + s.len();
        let exact_ok = tail.starts_with(s)
            && (next == norm.len() || ctx.syl_at.get(next).map_or(true, |v| !v.is_empty()));
        if exact_ok {
            if wall_inside(ctx.walls, idx, next) {
                return None;
            }
            idx = next;
        } else {
            // 输入侧与 s 模糊等价的合法音节前缀（长度取预建索引）
            let mut matched = None;
            let lens: &[u8] = ctx
                .syl_at
                .get(idx)
                .map(|v| v.as_slice())
                .unwrap_or(&[1, 2, 3, 4, 5, 6]);
            // 最长优先：等价类里更长的候选才是整音节消耗——升序会先吃短前缀
            // 留孤儿尾（tail="zhang" 对 zang：l=4 zhan≡zang 吃 4 留 "g"，真正
            // 的 l=5 zhang≡zang 整耗轮不到）。
            for &l in lens.iter().rev() {
                if l as usize > tail.len() || !tail.is_char_boundary(l as usize) {
                    continue;
                }
                let cand = &tail[..l as usize];
                if fuzzy.syl_eq(cand, s) {
                    matched = Some(l as usize);
                    break;
                }
            }
            match matched {
                Some(l) => {
                    if wall_inside(ctx.walls, idx, idx + l) {
                        return None;
                    }
                    idx += l;
                }
                None => {
                    if i + 1 != n_syl || tail.is_empty() {
                        return None;
                    }
                    // 末音节部分匹配：输入 tail 是 s 的模糊等价前缀
                    let consumed = fuzzy_partial(tail, s, fuzzy)?;
                    if wall_inside(ctx.walls, idx, idx + consumed) {
                        return None;
                    }
                    idx += consumed;
                    let typed_last = consumed;
                    if typed_last < 1 || (n_syl >= 3 && typed_last < 2) {
                        return None;
                    }
                    return Some((idx - pos, true));
                }
            }
        }
        // 中间边界必须是完整切分点
        if i + 1 < n_syl && (idx >= norm.len() || !ctx.segs[idx]) {
            return None;
        }
    }
    Some((idx - pos, false))
}

/// 输入 tail（非完整音节）是否为词音节 s 的模糊等价前缀：
/// fold(tail) 是 fold(s) 的真前缀。返回消耗字节数（= tail.len()）。
/// 不设原始长度守卫——zh/ch/sh 折叠后比原串短，tail="sh"（2 字节）应是
/// s="si"（2 字节）的真前缀，按字节数比较会误杀；fold 长度比较已足够，
/// 超长 tail 由 fold_into 的 usize::MAX 哨兵挡住（lt < ls 恒假）。
fn fuzzy_partial(tail: &str, s: &str, fuzzy: crate::fuzzy::Fuzzy) -> Option<usize> {
    let mut bt = [0u8; 16];
    let mut bs = [0u8; 16];
    let lt = fuzzy.fold_into(tail, &mut bt);
    let ls = fuzzy.fold_into(s, &mut bs);
    if lt < ls && bt[..lt] == bs[..lt] {
        Some(tail.len())
    } else {
        None
    }
}

/// 归一化音节串：小写、ü→v、空白折叠为单空格。
/// 绝大多数词库行已是标准形态，直接借用原切片（零分配）；
/// 否则分配归一化后再泄漏成 'static。
fn norm_py(py: &'static str) -> &'static str {
    let py = py.trim();
    let fast = py.bytes().all(|b| b.is_ascii_lowercase() || b == b' ')
        && !py.contains("  ")
        && !py.starts_with(' ')
        && !py.ends_with(' ');
    if fast {
        return py;
    }
    let norm: String = py
        .to_lowercase()
        .replace('ü', "v")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Box::leak(norm.into_boxed_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ent(word: &'static str, py: &'static str, weight: f64) -> DictEntry {
        DictEntry::new(word, py, weight)
    }

    fn mini(entries: &[(&'static str, &'static str, f64)]) -> Dictionary {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut total = 0usize;
        let mut weight_sum = 0.0;
        for (w, p, wt) in entries {
            let e = ent(w, p, *wt);
            let first = e.py.split(' ').next().unwrap();
            weight_sum += e.weight;
            by_first.entry(first).or_default().push(e);
            total += 1;
        }
        Dictionary { by_first, total, weight_sum }
    }

    /// Bug 1 回归：match_span 必须返回相对 pos 的消耗字节数。
    #[test]
    fn match_span_reports_consumed_bytes() {
        let dict = mini(&[("你好", "ni hao", 100.0), ("你", "ni", 50.0), ("好", "hao", 10.0)]);
        let segs = [true; 8];
        let at0: Vec<_> = dict.match_span("nihao", 0, &segs);
        let get = |out: &[(&'static str, f64, usize, usize, bool)], w: &str| {
            out.iter().find(|x| x.0 == w).map(|x| x.2).expect("未找到词条")
        };
        assert_eq!(get(&at0, "你好"), 5, "nihao 整词消耗 5 字节");
        assert_eq!(get(&at0, "你"), 2, "ni 消耗 2 字节");
        let at2: Vec<_> = dict.match_span("nihao", 2, &segs);
        assert_eq!(get(&at2, "好"), 3, "pos=2 处 hao 消耗 3 字节（而非绝对位置 5）");
    }

    /// 过冲约束（2026-11 修复）: 3+ 音节词的末音节只打了 1 个字母时不得
    /// 部分匹配（shijian ≠ 是佳能 shi jia neng）；已输入 ≥2 字母才放行。
    /// 1-2 音节词不受影响（zhongg → 中国 是 M1/E2E 钉死的 SPEC 行为）。
    #[test]
    fn overshoot_partial_requires_two_letters_in_long_words() {
        let dict = mini(&[
            ("是佳能", "shi jia neng", 100_000.0),
            ("中国", "zhong guo", 280.0),
        ]);
        // 切分点: shijian → [0]=T/[3]=shi/[6]=shijia；shijiane 同理多一位
        let segs7 = [true, false, false, true, false, false, true, false];
        let r = dict.match_span("shijian", 0, &segs7);
        assert!(
            !r.iter().any(|x| x.0 == "是佳能"),
            "末音节 neng 只打了 n，不得命中: {r:?}"
        );
        let segs8 = [true, false, false, true, false, false, true, false, false];
        let r = dict.match_span("shijiane", 0, &segs8);
        assert!(
            r.iter().any(|x| x.0 == "是佳能"),
            "已打 ne（≥2 字母）应命中: {r:?}"
        );
        // 2 音节词 1 字母前缀行为保持
        let segs6 = [true, false, false, false, false, true, false];
        let r = dict.match_span("zhongg", 0, &segs6);
        assert!(r.iter().any(|x| x.0 == "中国"), "zhongg→中国 不受影响: {r:?}");
    }

    /// 测试用 syl_at 预建（镜像 engine::seg_index 的音节长度扫描，无墙）。
    fn syl_index(norm: &str, fuzzy: crate::fuzzy::Fuzzy) -> Vec<Vec<u8>> {
        let mut at = vec![Vec::new(); norm.len()];
        for i in 0..norm.len() {
            let rest = &norm[i..];
            for l in 1..=6.min(rest.len()) {
                if rest.is_char_boundary(l) && fuzzy.is_syllable_compat(&rest[..l]) {
                    at[i].push(l as u8);
                }
            }
        }
        at
    }

    fn fctx<'a>(segs: &'a [bool], at: &'a [Vec<u8>], fuzzy: crate::fuzzy::Fuzzy) -> MatchCtx<'a> {
        MatchCtx { segs, syl_at: at, walls: &[], fuzzy }
    }

    /// 模糊方向回归（2026-12-09 复核 P1）：贪心快路径不得越过音节边界吃短
    /// 前缀——tail="shang" 对词音节 shan，旧代码吃 4 字节留孤儿 "g"，整音节
    /// 等价匹配（shang≡shan）永不可达。
    #[test]
    fn fuzzy_whole_syllable_not_greedy_prefix() {
        let dict = mini(&[("山", "shan", 100.0)]);
        let mut w = Vec::new();
        let fuzzy = crate::fuzzy::Fuzzy::parse("an-ang", &mut w);
        assert!(w.is_empty());
        let norm = "shang";
        let at = syl_index(norm, fuzzy);
        let segs = vec![true; norm.len() + 1];
        let ctx = fctx(&segs, &at, fuzzy);
        let r = dict.match_span_ctx(norm, 0, &ctx);
        let shan = r.iter().find(|x| x.0 == "山").expect("shang 应命中 山(an-ang)");
        assert_eq!(shan.2, 5, "整音节消耗 5 字节（旧代码贪心吃 4 留孤儿 g）");
        assert!(!shan.4, "完整匹配非部分");
    }

    /// lens 最长优先回归：tail="zhang" 对 zang，升序会先吃 zhan≡zang 的
    /// 4 字节留孤儿 "g"；最长优先吃 5 整耗。
    #[test]
    fn fuzzy_lens_longest_first_whole_consume() {
        let dict = mini(&[("藏", "zang", 90.0)]);
        let mut w = Vec::new();
        let fuzzy = crate::fuzzy::Fuzzy::parse("zh-z", &mut w);
        let norm = "zhang";
        let at = syl_index(norm, fuzzy);
        let segs = vec![true; norm.len() + 1];
        let ctx = fctx(&segs, &at, fuzzy);
        let r = dict.match_span_ctx(norm, 0, &ctx);
        let zang = r.iter().find(|x| x.0 == "藏").expect("zhang 应命中 藏(zh-z)");
        assert_eq!(zang.2, 5, "整音节消耗 5 字节");
        assert!(!zang.4);
    }

    /// fuzzy_partial 原始长度守卫回归：zh/ch/sh 折叠后比原串短，
    /// tail="sh"（2 字节）是 fold("si")="si" 的真前缀——按字节数比较
    /// （旧守卫 2>=2）会误杀边打边出。
    #[test]
    fn fuzzy_partial_fold_prefix_not_raw_length() {
        let dict = mini(&[("老西", "lao si", 50.0)]);
        let mut w = Vec::new();
        let fuzzy = crate::fuzzy::Fuzzy::parse("sh-s", &mut w);
        let norm = "laosh";
        let at = syl_index(norm, fuzzy);
        let segs = vec![true; norm.len() + 1];
        let ctx = fctx(&segs, &at, fuzzy);
        let r = dict.match_span_ctx(norm, 0, &ctx);
        let lx = r.iter().find(|x| x.0 == "老西").expect("laosh 应部分命中 老西");
        assert_eq!(lx.2, 5, "消耗全部输入");
        assert!(lx.4, "末音节 sh 是 si 的模糊前缀 → 部分匹配");
    }
}
