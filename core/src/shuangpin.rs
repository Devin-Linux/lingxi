//! 双拼方案（R9，ROADMAP #12）：键位表不手抄——把 Rime 官方 schema 的
//! xform/derive 代数链机械跑在 `SYLLABLES` 全表上，首次使用时推导
//! 「音节→两键」正排表与含别名的反排表（OnceLock 缓存）。
//!
//! 规则链来源（rime/rime-double-pinyin master，2026-11 核对原文）：
//! - 小鹤  double_pinyin_flypy.schema.yaml
//! - 自然码 double_pinyin.schema.yaml
//! - 微软  double_pinyin_mspy.schema.yaml（ing 在分号键 `;`，前端组合态需放行）
//!
//! 语义与 Rime 对齐的三处关键取舍（测试钉死）：
//! 1. 正排码 = xform 主链结果（derive 只进反排）；derive 别名（jv=ju、
//!    小鹤 ad=ai）按链序先到先得——mspy 的 jv 归 ju 而非 jue（T/V 别名
//!    在链尾，与真实微软双拼 v=ü 习惯一致）。
//! 2. 零声母：主链给的 (a/e/o 起头) 拼写天然合法（an、ai、ou 等直打），
//!    derive 派生官方「首字母+韵母码」形（aj、ad、ef…）；唯 ao 在
//!    flypy/zrm 的 derive 派生是死路（aoo），补一条显式兼容别名
//!    （flypy ac、zrm ak）——官方键位图即此打法。
//! 3. 单字母语气音节（n/ng/m/hm/hng）与 mspy 的 o（主链 1 键）不进双拼
//!    表——Rime 同款不可键入，覆盖测试列为预期例外。

use std::collections::HashMap;
use std::sync::OnceLock;

use Step::{D, X}; // 链表数据里的裸变体构造

/// 输入方案。`QuanPin` 为缺省（全拼，`'` 仅作撇号分音节墙）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Scheme {
    #[default]
    QuanPin,
    Flypy,
    Zrm,
    Mspy,
}

impl Scheme {
    /// 配置解析：认中英文别名；不认识返回 None（调用方回落 QuanPin 并告警）。
    pub fn parse(s: &str) -> Option<Scheme> {
        match s.trim().to_lowercase().as_str() {
            "" | "quanpin" | "全拼" | "full" | "qp" => Some(Scheme::QuanPin),
            "flypy" | "小鹤" | "xiaohe" | "xh" => Some(Scheme::Flypy),
            "zrm" | "ziranma" | "自然码" => Some(Scheme::Zrm),
            "mspy" | "ms" | "weiruan" | "微软" => Some(Scheme::Mspy),
            _ => None,
        }
    }

    /// 双拼方案才需要前端放行的附加键：微软双拼的 ing 在分号键。
    pub fn extra_key(self) -> Option<char> {
        match self {
            Scheme::Mspy => Some(';'),
            _ => None,
        }
    }

    /// 中文名（日志/配置回显用）。
    pub fn zh_name(self) -> &'static str {
        match self {
            Scheme::QuanPin => "全拼",
            Scheme::Flypy => "小鹤",
            Scheme::Zrm => "自然码",
            Scheme::Mspy => "微软",
        }
    }

    fn is_shuangpin(self) -> bool {
        self != Scheme::QuanPin
    }
}

/// 代数链单步。X = xform（命中即替换），D = derive（命中追加别名，原拼写
/// 保留并继续走后续规则——与 Rime algebra 语义一致）。
#[derive(Clone, Copy)]
enum Step {
    X(XKind),
    D(DKind),
}

#[derive(Clone, Copy)]
enum XKind {
    /// X$ → r（纯后缀替换，可多模式：i?ong$/ing|uai$/er|[uv]an$…）
    Suf(&'static [&'static str], char),
    /// (.)X$ → $1r（要求后缀前至少 1 字符，否则不命中——零声母直打形靠它保住）
    Suf1(&'static str, char),
    /// [uv]X$ → r（末段 X，其前一字符 ∈ cls）
    SufCls(&'static str, &'static [u8], char),
    /// ^X → r（声母 zh/ch/sh）
    Pre(&'static str, char),
    /// ^([aoe])(ng)?$ → $1$1$2（flypy/zrm 零声母双写：a→aa、ang→aang）
    ZeroAeoNg,
    /// ^([ae])(.*)$ → $1$1$2（mspy：a/e 起头全双写首字母，o 不写——靠 o 前缀别名）
    DouAE,
}

#[derive(Clone, Copy)]
enum DKind {
    /// ^([jqxy])u$ → $1v（ju→jv 别名）
    JqxyU,
    /// ^([aoe])([ioun])$ → $1$1$2（ai→aai，续走后续规则得 ad 等）
    ZeroAlias,
    /// ^([aoe].*)$ → o$1（mspy：a/e/o 起头全部派生 o 前缀形，o→oo）
    OPrefix,
    /// T$ → V（mspy：üe 码 t 的 v 形别名，链尾）
    TV,
}

const VOWELS_AEO: &[u8] = b"aoe";
const VOWELS_AE: &[u8] = b"ae";
const UV: &[u8] = b"uv";
const IU: &[u8] = b"iu";
const JQXY: &[u8] = b"jqxy";
const IOUN: &[u8] = b"ioun";

/// xform 单步。链内约定（与 Rime 语义逐字对齐）：
/// - ^声母替换产出**大写**标记（U/I/V）——后续后缀模式全是小写，
///   大写标记因此不会被 [iu]/[uv] 类或 uai$ 等后缀误匹配
///   （Rime 靠大小写区分，如 shai→"Uai" 不得命中 uai$）；
/// - 韵母替换产出**大写**码字母；xlit 在链尾统一小写化；
/// - SufCls 的 [uv]e$ 类模式匹配「类字符+后缀」整体（剥 p.len()+1 字节）。
fn apply_x(k: XKind, s: &str) -> Option<String> {
    let b = s.as_bytes();
    match k {
        XKind::Suf(pats, r) => pats
            .iter()
            .find(|p| s.ends_with(*p))
            .map(|p| format!("{}{}", &s[..s.len() - p.len()], r)),
        XKind::Suf1(p, r) => {
            if s.len() > p.len() && s.ends_with(p) {
                Some(format!("{}{}", &s[..s.len() - p.len()], r))
            } else {
                None
            }
        }
        XKind::SufCls(p, cls, r) => {
            if s.len() > p.len()
                && s.ends_with(p)
                && cls.contains(&b[b.len() - p.len() - 1])
            {
                Some(format!("{}{}", &s[..s.len() - p.len() - 1], r))
            } else {
                None
            }
        }
        XKind::Pre(p, r) => {
            if s.starts_with(p) {
                Some(format!("{}{}", r, &s[p.len()..]))
            } else {
                None
            }
        }
        XKind::ZeroAeoNg => {
            if (s.len() == 1 && VOWELS_AEO.contains(&b[0])) || s == "ang" || s == "eng" || s == "ong"
            {
                Some(format!("{}{}", &s[..1], s))
            } else {
                None
            }
        }
        XKind::DouAE => {
            if VOWELS_AE.contains(&b[0]) {
                Some(format!("{}{}", &s[..1], s))
            } else {
                None
            }
        }
    }
}

fn apply_d(k: DKind, s: &str) -> Option<String> {
    let b = s.as_bytes();
    match k {
        DKind::JqxyU => {
            if s.len() == 2 && JQXY.contains(&b[0]) && b[1] == b'u' {
                Some(format!("{}v", &s[..1]))
            } else {
                None
            }
        }
        DKind::ZeroAlias => {
            if s.len() == 2 && VOWELS_AEO.contains(&b[0]) && IOUN.contains(&b[1]) {
                Some(format!("{}{}", &s[..1], s))
            } else {
                None
            }
        }
        DKind::OPrefix => {
            if VOWELS_AEO.contains(&b[0]) {
                Some(format!("o{s}"))
            } else {
                None
            }
        }
        DKind::TV => {
            // 链内 T 已是 [uv]e$/T 产出的大写标记（mspy derive/T$/V/ 原样）
            if s.ends_with('T') {
                Some(format!("{}V", &s[..s.len() - 1]))
            } else {
                None
            }
        }
    }
}

/// 三方案规则链（逐条对应 schema，顺序即语义——后缀规则先于 ^声母规则时
/// 组合串照样被后续 ^规则 收拾，如 flypy zhun→un$ 得 zhy→^zh 得 vy）。
fn chain(scheme: Scheme) -> &'static [Step] {
    match scheme {
        Scheme::Flypy => &[
            D(DKind::JqxyU),
            D(DKind::ZeroAlias),
            X(XKind::ZeroAeoNg),
            X(XKind::Suf(&["iu"], 'Q')),
            X(XKind::Suf1("ei", 'W')),
            X(XKind::Suf(&["uan"], 'R')),
            X(XKind::SufCls("e", UV, 'T')),
            X(XKind::Suf(&["un"], 'Y')),
            X(XKind::Pre("sh", 'U')),
            X(XKind::Pre("ch", 'I')),
            X(XKind::Pre("zh", 'V')),
            X(XKind::Suf(&["uo"], 'O')),
            X(XKind::Suf(&["ie"], 'P')),
            X(XKind::Suf(&["iong", "ong"], 'S')),
            X(XKind::Suf(&["uai", "ing"], 'K')),
            X(XKind::Suf1("ai", 'D')),
            X(XKind::Suf1("en", 'F')),
            X(XKind::Suf1("eng", 'G')),
            X(XKind::SufCls("ang", IU, 'L')),
            X(XKind::Suf1("ang", 'H')),
            X(XKind::Suf(&["ian"], 'M')),
            X(XKind::Suf1("an", 'J')),
            X(XKind::Suf1("ou", 'Z')),
            X(XKind::SufCls("a", IU, 'X')),
            X(XKind::Suf(&["iao"], 'N')),
            X(XKind::Suf1("ao", 'C')),
            X(XKind::Suf(&["ui"], 'V')),
            X(XKind::Suf(&["in"], 'B')),
        ],
        Scheme::Zrm => &[
            D(DKind::JqxyU),
            D(DKind::ZeroAlias),
            X(XKind::ZeroAeoNg),
            X(XKind::Suf(&["iu"], 'Q')),
            X(XKind::SufCls("a", IU, 'W')),
            X(XKind::SufCls("an", UV, 'R')),
            X(XKind::SufCls("e", UV, 'T')),
            X(XKind::Suf(&["uai", "ing"], 'Y')),
            X(XKind::Pre("sh", 'U')),
            X(XKind::Pre("ch", 'I')),
            X(XKind::Pre("zh", 'V')),
            X(XKind::Suf(&["uo"], 'O')),
            X(XKind::SufCls("n", UV, 'P')),
            X(XKind::Suf(&["iong", "ong"], 'S')),
            X(XKind::SufCls("ang", IU, 'D')),
            X(XKind::Suf1("en", 'F')),
            X(XKind::Suf1("eng", 'G')),
            X(XKind::Suf1("ang", 'H')),
            X(XKind::Suf(&["ian"], 'M')),
            X(XKind::Suf1("an", 'J')),
            X(XKind::Suf(&["iao"], 'C')),
            X(XKind::Suf1("ao", 'K')),
            X(XKind::Suf1("ai", 'L')),
            X(XKind::Suf1("ei", 'Z')),
            X(XKind::Suf(&["ie"], 'X')),
            X(XKind::Suf(&["ui"], 'V')),
            X(XKind::Suf1("ou", 'B')),
            X(XKind::Suf(&["in"], 'N')),
        ],
        Scheme::Mspy => &[
            D(DKind::JqxyU),
            D(DKind::OPrefix),
            X(XKind::DouAE),
            X(XKind::Suf(&["iu"], 'Q')),
            X(XKind::SufCls("a", IU, 'W')),
            // er$|[uv]an$/R/：拆两步（纯后缀 er 与类后缀 [uv]an 模式互斥）
            X(XKind::SufCls("an", UV, 'R')),
            X(XKind::Suf(&["er"], 'R')),
            X(XKind::SufCls("e", UV, 'T')),
            X(XKind::Suf(&["uai", "v"], 'Y')),
            X(XKind::Pre("sh", 'U')),
            X(XKind::Pre("ch", 'I')),
            X(XKind::Pre("zh", 'V')),
            X(XKind::Suf(&["uo"], 'O')),
            X(XKind::SufCls("n", UV, 'P')),
            X(XKind::Suf(&["iong", "ong"], 'S')),
            X(XKind::SufCls("ang", IU, 'D')),
            X(XKind::Suf1("en", 'F')),
            X(XKind::Suf1("eng", 'G')),
            X(XKind::Suf1("ang", 'H')),
            X(XKind::Suf(&["ian"], 'M')),
            X(XKind::Suf1("an", 'J')),
            X(XKind::Suf(&["iao"], 'C')),
            X(XKind::Suf1("ao", 'K')),
            X(XKind::Suf1("ai", 'L')),
            X(XKind::Suf1("ei", 'Z')),
            X(XKind::Suf(&["ie"], 'X')),
            X(XKind::Suf(&["ui"], 'V')),
            D(DKind::TV),
            X(XKind::Suf1("ou", 'B')),
            X(XKind::Suf(&["in"], 'N')),
            X(XKind::Suf(&["ing"], ';')),
        ],
        Scheme::QuanPin => &[],
    }
}

/// 官方零声母「首字母+韵母码」兼容别名（推导死角补丁，见模块注释取舍 2）：
/// (方案, 两键码) → 音节。ao 的韵母码 flypy=c、zrm=k（ba_i→bd 类比得）。
const COMPAT_ALIASES: &[(Scheme, &str, &str)] = &[
    (Scheme::Flypy, "ac", "ao"),
    (Scheme::Zrm, "ak", "ao"),
];

/// 同码冲突裁决表（Rime 本身即有同码：nue/nve 同为 nt、lue/lve 同为 lt、
/// lo/luo 同为 lo——[uv]e$ 一律 T、uo$ 一律 O）：前者让位后者。
/// v 形是本库词库规范拼写（略=lve、虐=nve，2026-11 定案）；luo 高频于 lo。
const REV_PREFER: &[(&str, &str)] = &[("lue", "lve"), ("nue", "nve"), ("lo", "luo")];

/// 双拼下不可键入的音节（覆盖测试的预期例外）：单字母语气音节各方案皆然；
/// mspy 的 o 主链只得 1 键（oo 别名可打）。
fn unencodable(scheme: Scheme) -> &'static [&'static str] {
    match scheme {
        Scheme::Mspy => &["n", "ng", "m", "hm", "hng", "o"],
        _ => &["n", "ng", "m", "hm", "hng"],
    }
}

/// 推导一张方案的双拼表。返回 (正排: 音节→两键码, 反排: 两键码→音节)。
/// 反排含 derive 别名与兼容别名；先到先得（音节表序=优先级）。
/// 链尾 xlit：链内大写标记统一小写化。语气音节（n/ng/m/hm/hng；mspy 的 o）
/// 不占正排码也不以主链身份占反排——但它们的 derive 别名（如 mspy oo→o）
/// 照常收进反排。
fn build_tables(scheme: Scheme) -> (HashMap<&'static str, String>, HashMap<String, &'static str>) {
    assert!(scheme.is_shuangpin());
    let mut fwd: HashMap<&'static str, String> = HashMap::new();
    let mut rev: HashMap<String, &'static str> = HashMap::new();
    for &syl in crate::syllables::SYLLABLES {
        // (拼写, 是否主链出身)；xform 原地替换，derive 追加
        let mut spellings: Vec<(String, bool)> = vec![(syl.to_string(), true)];
        for step in chain(scheme) {
            match *step {
                Step::X(k) => {
                    for (s, _) in spellings.iter_mut() {
                        if let Some(t) = apply_x(k, s) {
                            *s = t;
                        }
                    }
                }
                Step::D(k) => {
                    let mut add = Vec::new();
                    for (s, _) in &spellings {
                        if let Some(t) = apply_d(k, s) {
                            add.push((t, false));
                        }
                    }
                    spellings.extend(add);
                }
            }
        }
        // xlit（链尾统一小写化）
        for (s, _) in spellings.iter_mut() {
            *s = s.to_lowercase();
        }
        let primary = spellings.iter().find(|(_, prim)| *prim).map(|(s, _)| s.clone());
        // 主链结果作正排码；两键码（小写字母或 mspy 分号）进反排
        if let Some(p) = primary {
            if valid_code(&p) && !unencodable(scheme).contains(&syl) {
                rev_entry_prefer_v(&mut rev, &p, syl);
                // 正排只收反排归属仍属于自己的音节（lue/nue 让位 v 形后
                // 不再出现在正排——它们经别名仍可反查）
                if rev.get(&p) == Some(&syl) {
                    fwd.insert(syl, p.clone());
                }
            }
        }
        for (s, is_primary) in &spellings {
            if *is_primary || !valid_code(s) {
                continue;
            }
            rev_entry_prefer_v(&mut rev, s, syl);
        }
    }
    // v 形让位是跨回合的（lue 先入 fwd，lve 后覆盖 rev）——收尾统一清理
    let stale: Vec<&'static str> = fwd
        .iter()
        .filter(|(syl, code)| rev.get(code.as_str()) != Some(&**syl))
        .map(|(syl, _)| *syl)
        .collect();
    for syl in stale {
        fwd.remove(syl);
    }
    for (sc, code, syl) in COMPAT_ALIASES {
        if *sc == scheme {
            rev.entry(code.to_string()).or_insert(syl);
        }
    }
    (fwd, rev)
}

fn valid_code(s: &str) -> bool {
    s.len() == 2
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b == b';')
}

/// 反排插入：v 形优先（REV_PREFER），其余先到先得。
fn rev_entry_prefer_v(rev: &mut HashMap<String, &'static str>, code: &str, syl: &'static str) {
    match rev.get(code) {
        Some(cur) if REV_PREFER.iter().any(|(from, to)| cur == from && *to == syl) => {
            rev.insert(code.to_string(), syl);
        }
        Some(_) => {}
        None => {
            rev.insert(code.to_string(), syl);
        }
    }
}

fn tables(scheme: Scheme) -> &'static (HashMap<&'static str, String>, HashMap<String, &'static str>) {
    static FLYPY: OnceLock<(HashMap<&'static str, String>, HashMap<String, &'static str>)> =
        OnceLock::new();
    static ZRM: OnceLock<(HashMap<&'static str, String>, HashMap<String, &'static str>)> =
        OnceLock::new();
    static MSPY: OnceLock<(HashMap<&'static str, String>, HashMap<String, &'static str>)> =
        OnceLock::new();
    match scheme {
        Scheme::Flypy => FLYPY.get_or_init(|| build_tables(Scheme::Flypy)),
        Scheme::Zrm => ZRM.get_or_init(|| build_tables(Scheme::Zrm)),
        Scheme::Mspy => MSPY.get_or_init(|| build_tables(Scheme::Mspy)),
        Scheme::QuanPin => unreachable!("全拼无双拼表"),
    }
}

/// 尾单键的声母前缀展开（v/i/u → zh/ch/sh，与三方案的 ^声母键位一致）；
/// 其余单键原样透传（a/e/o 起头交引擎零声母 partial 机制）。
fn initial_prefix(k: &str) -> &'static str {
    match k {
        "v" => "zh",
        "i" => "ch",
        "u" => "sh",
        _ => "",
    }
}

/// 双拼解码：原始键串 → (全拼 flat 串, 撇号墙位)。
/// - `'` 为组分隔：组内两键一音节查反排表；组间落墙（音节强制切分点）；
/// - 组尾单键 = 声母前缀（flat 以声母字母收尾，交引擎既有 partial 机制）；
/// - 任一两键组不在反排表 → None（严格语义，调用方按空候选处理）。
/// 组内键只认 [a-z';]（清洗已由 Engine::prepare 完成）。
pub fn decode(raw: &str, scheme: Scheme) -> Option<(String, Vec<usize>)> {
    decode_bounds(raw, scheme).map(|(flat, walls, _)| (flat, walls))
}

/// decode 的带界版本（前缀候选用，2026-11-26）：额外返回**组对齐边界表**
/// `(flat 末位, raw 末位)`——每个完整两键组结束处一条，raw 末位 = 到该处已
/// 消费的原始键数（含分隔撇号）。双拼下音节边界只能落在两键组上：引擎的
/// 切分点在 flat（全拼）上算，可能与键组错位（an+gan 的 flat 可切 ang|an），
/// 前缀候选只在组边界取，前端按 raw 末位切剩余键串才不会切进半组。
/// 组尾单键（声母前缀）不是完整音节，不进边界表。
pub fn decode_bounds(
    raw: &str,
    scheme: Scheme,
) -> Option<(String, Vec<usize>, Vec<(usize, usize)>)> {
    let (_, rev) = tables(scheme);
    let mut flat = String::new();
    let mut walls: Vec<usize> = Vec::new();
    let mut bounds: Vec<(usize, usize)> = Vec::new();
    let mut raw_at = 0usize; // 已消费的 raw 字节数（组间撇号每组 +1）
    let groups: Vec<&str> = raw.split('\'').collect();
    for (gi, group) in groups.iter().enumerate() {
        if gi > 0 {
            walls.push(flat.len());
            raw_at += 1;
        }
        if group.is_empty() {
            continue;
        }
        let b = group.as_bytes();
        let mut k = 0usize;
        while k < b.len() {
            if k + 2 <= b.len() {
                let code = &group[k..k + 2];
                let syl = rev.get(code)?;
                flat.push_str(syl);
                k += 2;
                bounds.push((flat.len(), raw_at + k));
            } else {
                let key = &group[k..k + 1];
                let p = initial_prefix(key);
                if p.is_empty() {
                    flat.push_str(key);
                } else {
                    flat.push_str(p);
                }
                k += 1;
            }
        }
        // 组以完整两键组收尾且后面紧跟分隔撇号：末条边界越过该撇号——剩余
        // 键串不以撇号开头（与全拼口径一致：xi'an 选「西」剩 an）
        if k == b.len() && gi + 1 < groups.len() {
            if let Some(last) = bounds.last_mut() {
                if last.0 == flat.len() {
                    last.1 = raw_at + k + 1;
                }
            }
        }
        raw_at += b.len();
    }
    walls.dedup();
    Some((flat, walls, bounds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syllables::{is_syllable, SYLLABLES};

    /// 前缀候选的组对齐边界表：每条 = 一个完整两键组结束处，raw 末位含分隔撇号；
    /// 组尾单键不进表。解码结果与 decode 逐字节一致。
    #[test]
    fn decode_bounds_tracks_group_boundaries() {
        let s = Scheme::Flypy;
        // ni hc = ni|hao：两组，flat 末位 2 / 5，raw 末位 2 / 4
        let (flat, walls, bounds) = decode_bounds("nihc", s).unwrap();
        assert_eq!((flat.as_str(), walls.as_slice()), ("nihao", &[] as &[usize]));
        assert_eq!(bounds, vec![(2, 2), (5, 4)]);
        // 带撇号：ni'hc → 墙位 2；第一组末边界越过撇号（raw 末位 3），
        // 第二组 raw 末位 5
        let (flat, walls, bounds) = decode_bounds("ni'hc", s).unwrap();
        assert_eq!((flat.as_str(), walls.as_slice()), ("nihao", &[2][..]));
        assert_eq!(bounds, vec![(2, 3), (5, 5)]);
        // 组尾带单键的组：末条边界在单键之前（单键不是完整音节），其后
        // 即使跟撇号也不越过（"nic'h"：单键 c 属前组，撇号不归它）
        let (_, _, bounds) = decode_bounds("nic", s).unwrap();
        assert_eq!(bounds, vec![(2, 2)]);
        let (_, walls, bounds) = decode_bounds("nic'h", s).unwrap();
        assert_eq!((walls.as_slice(), bounds), (&[3][..], vec![(2, 2)]));
        // 组尾单键（声母前缀）不成边界
        let (_, _, bounds) = decode_bounds("nih", s).unwrap();
        assert_eq!(bounds, vec![(2, 2)]);
        // 非法码组 → None（与 decode 同语义）
        assert!(decode_bounds("niZZ", s).is_none());
        // decode 仍是带界版本的投影
        let (f, w, _) = decode_bounds("vl", s).unwrap();
        assert_eq!(dec("vl", s).unwrap(), (f, w));
    }

    fn dec(keys: &str, scheme: Scheme) -> Option<(String, Vec<usize>)> {
        decode(keys, scheme)
    }

    /// 覆盖 + 单射：每个可键入音节恰好得到 2 键码，且码互不相同。
    #[test]
    fn tables_cover_all_syllables_injectively() {
        for scheme in [Scheme::Flypy, Scheme::Zrm, Scheme::Mspy] {
            let (fwd, rev) = build_tables(scheme);
            let skip = unencodable(scheme);
            // u 形让位 v 形的音节不进正排（别名仍可反查）
            let prefer_from: Vec<&str> = REV_PREFER.iter().map(|(f, _)| *f).collect();
            let mut expect: Vec<&str> = SYLLABLES
                .iter()
                .copied()
                .filter(|s| !skip.contains(s) && !prefer_from.contains(s))
                .collect();
            expect.sort_unstable();
            let mut got: Vec<&str> = fwd.keys().copied().collect();
            got.sort_unstable();
            assert_eq!(got, expect, "{scheme:?}: 正排应恰好覆盖全部可键入音节");
            for (syl, code) in &fwd {
                assert_eq!(code.len(), 2, "{scheme:?} {syl}: 码长必须为 2，得 {code:?}");
                assert_eq!(rev.get(code), Some(syl), "{scheme:?} {code}: 正反排应互逆");
            }
            let mut codes: Vec<&String> = fwd.values().collect();
            codes.sort();
            let n = codes.len();
            codes.dedup();
            assert_eq!(codes.len(), n, "{scheme:?}: 码必须单射");
        }
    }

    #[test]
    fn flypy_pins() {
        let s = Scheme::Flypy;
        // 官方样例（xhup 键位图）：vl=装 ul=双 xl=想 nq=牛 mm=面 jk=京 pb=拼
        for (keys, pinyin) in [
            ("vl", "zhuang"),
            ("ul", "shuang"),
            ("xl", "xiang"),
            ("nq", "niu"),
            ("mm", "mian"),
            ("jk", "jing"),
            ("pb", "pin"),
            ("hc", "hao"),
            ("ni", "ni"),
            ("vu", "zhu"),
            ("uy", "shun"),
        ] {
            assert_eq!(dec(keys, s).expect(keys).0, pinyin, "{keys} → {pinyin}");
        }
        // 零声母：直打形 + 首字母+韵母码形 + ao 兼容别名
        for (keys, pinyin) in [
            ("aa", "a"), ("ee", "e"), ("oo", "o"),
            ("ad", "ai"), ("aj", "an"), ("ah", "ang"), ("ac", "ao"),
            ("ef", "en"), ("eg", "eng"), ("ew", "ei"), ("oz", "ou"),
            ("er", "er"), ("an", "an"), ("ai", "ai"), ("ao", "ao"),
        ] {
            assert_eq!(dec(keys, s).unwrap().0, pinyin, "{keys} → {pinyin}");
        }
        // derive 别名：jqxy + ü
        assert_eq!(dec("jv", s).unwrap().0, "ju");
        assert_eq!(dec("yv", s).unwrap().0, "yu");
        // 组合 + 撇号墙：xi'aj = xi|an；ni'hc = ni|hao
        assert_eq!(dec("xi'aj", s).unwrap(), ("xian".to_string(), vec![2]));
        assert_eq!(dec("ni'hc", s).unwrap(), ("nihao".to_string(), vec![2]));
        // 尾单键 = 声母前缀
        assert_eq!(dec("nih", s).unwrap().0, "nih");
        assert_eq!(dec("nis", s).unwrap().0, "nis");
        assert_eq!(dec("niv", s).unwrap().0, "nizh");
        // 非法两键组 → None（严格）
        assert_eq!(dec("xz", s), None);
        // 非法两键组（"zz" 是 zou 的合法码，用真正无主的 "qz"）
        assert_eq!(dec("qz", s), None);
        assert_eq!(dec("an'qz", s), None);
    }

    #[test]
    fn zrm_pins() {
        let s = Scheme::Zrm;
        for (keys, pinyin) in [
            ("hk", "hao"),
            ("ud", "shuang"),
            ("vr", "zhuan"),
            ("ld", "liang"),
            ("yy", "ying"),
            ("nq", "niu"),
            ("jw", "jia"),
            ("vw", "zhua"),
            ("vp", "zhun"),
            ("dp", "dun"),
            ("al", "ai"),
            ("ak", "ao"),
            ("aj", "an"),
            ("ah", "ang"),
            ("ez", "ei"),
            ("ef", "en"),
            ("ob", "ou"),
            ("er", "er"),
            ("aa", "a"),
            ("lv", "lv"), // zrm lü 直打 lv（无 v$ 规则，ü 留在 v 键）
            ("lt", "lve"), // 同码 v 形优先（略；lue/nue 与 lve/nve 同码）
            ("nt", "nve"),
        ] {
            assert_eq!(dec(keys, s).expect(keys).0, pinyin, "{keys} → {pinyin}");
        }
        assert_eq!(dec("jv", s).unwrap().0, "ju");
        assert_eq!(dec("xi'aj", s).unwrap(), ("xian".to_string(), vec![2]));
    }

    #[test]
    fn mspy_pins() {
        let s = Scheme::Mspy;
        for (keys, pinyin) in [
            ("al", "ai"),
            ("ak", "ao"),
            ("ah", "ang"),
            ("aa", "a"),
            ("ee", "e"),
            ("er", "er"),
            ("or", "er"),  // o 前缀别名
            ("oo", "o"),   // o 的可打形
            ("b;", "bing"),
            ("y;", "ying"),
            ("j;", "jing"),
            ("bn", "bin"),
            ("ny", "nv"),  // nü（微软 ü 在 Y 键）
            ("nv", "nve"), // nüe 的 T/V 别名
            ("ly", "lv"),  // lü
            ("xt", "xue"),
            ("yr", "yuan"),
            ("yp", "yun"),
            ("wj", "wan"),
            ("nq", "niu"),
            ("hd", "huang"),
            ("hk", "hao"),
        ] {
            assert_eq!(dec(keys, s).expect(keys).0, pinyin, "{keys} → {pinyin}");
        }
        // mspy 的 jqxy 别名 jv 续走 v$→y 规则成 jy；jv 归 T/V 别名（jue）
        assert_eq!(dec("jy", s).unwrap().0, "ju");
        assert_eq!(dec("jv", s).unwrap().0, "jue");
        assert_eq!(dec("xv", s).unwrap().0, "xue");
        assert_eq!(dec("xi'aj", s).unwrap(), ("xian".to_string(), vec![2]));
        assert_eq!(dec("ni'hk", s).unwrap(), ("nihao".to_string(), vec![2]));
        assert_eq!(dec("ni", s).unwrap().0, "ni");
    }

    #[test]
    fn scheme_parse_aliases() {
        assert_eq!(Scheme::parse("小鹤"), Some(Scheme::Flypy));
        assert_eq!(Scheme::parse("FLYPY"), Some(Scheme::Flypy));
        assert_eq!(Scheme::parse("自然码"), Some(Scheme::Zrm));
        assert_eq!(Scheme::parse("微软"), Some(Scheme::Mspy));
        assert_eq!(Scheme::parse("全拼"), Some(Scheme::QuanPin));
        assert_eq!(Scheme::parse("wubi"), None);
    }

    #[test]
    fn decode_empty_and_walls_dedup() {
        let s = Scheme::Flypy;
        assert_eq!(dec("", s).unwrap(), (String::new(), vec![]));
        // 撇号开头/连续：墙落同位去重
        assert_eq!(dec("'ni", s).unwrap(), ("ni".to_string(), vec![0]));
        assert_eq!(dec("ni'hc'", s).unwrap(), ("nihao".to_string(), vec![2, 5]));
    }

    /// 反排表里的每个码都对应合法音节（防推导把垃圾拼写当码）。
    #[test]
    fn reverse_map_values_are_syllables() {
        for scheme in [Scheme::Flypy, Scheme::Zrm, Scheme::Mspy] {
            let (_, rev) = build_tables(scheme);
            for (code, syl) in rev {
                assert!(valid_code(code.as_str()), "{scheme:?} 非法码 {code:?}");
                assert!(is_syllable(syl), "{scheme:?} {code} → 非 音节 {syl}");
            }
        }
    }
}


