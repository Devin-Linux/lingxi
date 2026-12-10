//! 模糊音（R9，ROADMAP #12）：11 组标准声/韵母对，位标志开关。
//!
//! 两个零分配原语（查询热路径，`match_span`/`seg_starts` 每音节调用）：
//! - `variants`：输入音节的等价变体集合（BFS 到不动点，与 `syl_eq` 的
//!   折叠语义严格一致——n-l 与 l-r 同开时 r/n 三元互通）；
//! - `syl_eq(a, b)`：折叠后全等。折叠方向固定（zh→z、l→n、h→f、
//!   ang→an…），双侧行进到不动点再比较，天然对称。
//!
//! 折叠只用于比较，不要求结果仍是合法音节（hao→fao）；变体集合的每项
//! 都经过音节表校验（非法拼写不进桶查找）。

/// 模糊音组（位标志，u16 至多 16 组）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Fuzzy(pub u16);

/// 组清单（规范名 = 配置写法；位序即 bit 序）。
pub const GROUPS: &[(&str, u16)] = &[
    ("zh-z", 1 << 0),
    ("ch-c", 1 << 1),
    ("sh-s", 1 << 2),
    ("n-l", 1 << 3),
    ("l-r", 1 << 4),
    ("f-h", 1 << 5),
    ("an-ang", 1 << 6),
    ("en-eng", 1 << 7),
    ("in-ing", 1 << 8),
    ("ian-iang", 1 << 9),
    ("uan-uang", 1 << 10),
];

const ZH_Z: u16 = 1 << 0;
const CH_C: u16 = 1 << 1;
const SH_S: u16 = 1 << 2;
const N_L: u16 = 1 << 3;
const L_R: u16 = 1 << 4;
const F_H: u16 = 1 << 5;
const AN_ANG: u16 = 1 << 6;
const EN_ENG: u16 = 1 << 7;
const IN_ING: u16 = 1 << 8;
const IAN_IANG: u16 = 1 << 9;
const UAN_UANG: u16 = 1 << 10;

/// 全部组（配置 `模糊音 = all` / `全部`）。
pub const ALL: u16 = ZH_Z | CH_C | SH_S | N_L | L_R | F_H | AN_ANG | EN_ENG | IN_ING | IAN_IANG | UAN_UANG;

impl Fuzzy {
    pub const fn off() -> Fuzzy {
        Fuzzy(0)
    }

    pub const fn all() -> Fuzzy {
        Fuzzy(ALL)
    }

    pub const fn on(self) -> bool {
        self.0 != 0
    }

    pub fn has(self, bit: u16) -> bool {
        self.0 & bit != 0
    }

    /// 解析配置值：逗号分隔组名（zh-z,ch-c,…）或 all/全部；空串 = 关。
    /// 未知组名进 warnings，不致命（与 cloud-llm.conf 解析同款宽容）。
    pub fn parse(spec: &str, warnings: &mut Vec<String>) -> Fuzzy {
        let spec = spec.trim();
        if spec.is_empty() {
            return Fuzzy::off();
        }
        if spec == "all" || spec == "全部" {
            return Fuzzy::all();
        }
        let mut bits = 0u16;
        for part in spec.split(',') {
            let name = part.trim().to_lowercase();
            if name.is_empty() {
                continue;
            }
            match GROUPS.iter().find(|(n, _)| *n == name) {
                Some((_, bit)) => bits |= bit,
                None => warnings.push(format!("模糊音组不认识: {name}（可选 {}或 all）", GROUPS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join("/"))),
            }
        }
        Fuzzy(bits)
    }

    /// 声母头单步（双向，可多出）：zh↔z、ch↔c、sh↔s、n↔l、l↔r、f↔h。
    /// 单字可同时命中多组（l 既属 n-l 又属 l-r），经 push 逐个产出。
    /// 仅供 for_variants 变体枚举；等价比较走 fold_step（单向），
    /// 两套语义不得混用（双向步会让 fold 振荡：an→ang→an）。
    fn head_steps(&self, syl: &str, push: &mut dyn FnMut(&[u8], usize)) {
        let b = syl.as_bytes();
        if b.len() >= 2 {
            let head = match &syl[..2] {
                "zh" if self.has(ZH_Z) => Some("z"),
                "ch" if self.has(CH_C) => Some("c"),
                "sh" if self.has(SH_S) => Some("s"),
                _ => None,
            };
            if let Some(h) = head {
                let mut buf = [0u8; 16];
                buf[..h.len()].copy_from_slice(h.as_bytes());
                buf[h.len()..h.len() + b.len() - 2].copy_from_slice(&b[2..]);
                push(&buf[..h.len() + b.len() - 2], h.len() + b.len() - 2);
                return;
            }
        }
        if b.is_empty() {
            return;
        }
        let ones: &[&str] = match b[0] {
            b'z' if self.has(ZH_Z) => &["zh"],
            b'c' if self.has(CH_C) => &["ch"],
            b's' if self.has(SH_S) => &["sh"],
            b'n' if self.has(N_L) => &["l"],
            b'l' if self.has(N_L) && self.has(L_R) => &["n", "r"],
            b'l' if self.has(N_L) => &["n"],
            b'l' if self.has(L_R) => &["r"],
            b'r' if self.has(L_R) => &["l"],
            b'f' if self.has(F_H) => &["h"],
            b'h' if self.has(F_H) => &["f"],
            _ => &[],
        };
        for h in ones {
            let mut buf = [0u8; 16];
            buf[..h.len()].copy_from_slice(h.as_bytes());
            buf[h.len()..h.len() + b.len() - 1].copy_from_slice(&b[1..]);
            let n = h.len() + b.len() - 1;
            push(&buf[..n], n);
        }
    }

    /// 韵母尾单步（双向）：Xng↔Xn（去 g/加 g，长尾优先；纯尾音节也合法，
    /// 用 >=——base 恒比 tail 短，结果非空）。
    /// 类字符守卫：短尾组（ang 等）不得吞掉长尾音节（xiang 的尾是 iang，
    /// 归 ian-iang 组管；an-ang 开时 xiang 不得等价 xian）。
    fn tail_step(self, syl: &str, buf: &mut [u8; 16]) -> Option<usize> {
        let b = syl.as_bytes();
        for (tail, bit, base) in [
            (&b"iang"[..], IAN_IANG, &b"ian"[..]),
            (&b"uang"[..], UAN_UANG, &b"uan"[..]),
            (&b"ang"[..], AN_ANG, &b"an"[..]),
            (&b"eng"[..], EN_ENG, &b"en"[..]),
            (&b"ing"[..], IN_ING, &b"in"[..]),
        ] {
            if self.has(bit) && b.ends_with(tail) && b.len() >= tail.len() && ok_tail(b, tail) {
                let keep = b.len() - tail.len();
                buf[..keep].copy_from_slice(&b[..keep]);
                buf[keep..keep + base.len()].copy_from_slice(base);
                return Some(keep + base.len());
            }
        }
        for (tail, bit, base) in [
            (&b"ian"[..], IAN_IANG, &b"iang"[..]),
            (&b"uan"[..], UAN_UANG, &b"uang"[..]),
            (&b"an"[..], AN_ANG, &b"ang"[..]),
            (&b"en"[..], EN_ENG, &b"eng"[..]),
            (&b"in"[..], IN_ING, &b"ing"[..]),
        ] {
            if self.has(bit) && b.ends_with(tail) && b.len() >= tail.len() && ok_tail(b, tail) {
                let keep = b.len() - tail.len();
                buf[..keep].copy_from_slice(&b[..keep]);
                buf[keep..keep + base.len()].copy_from_slice(base);
                return Some(keep + base.len());
            }
        }
        None
    }

    /// 单向折叠步（向规范形，保证终止）：声母头 zh→z/ch→c/sh→s、
    /// l→n、r→l、h→f；韵母尾去 g（iang→ian、uang→uan、ang→an、
    /// eng→en、ing→in，长尾优先）。
    fn fold_step(self, syl: &str, buf: &mut [u8; 16]) -> Option<usize> {
        let b = syl.as_bytes();
        if b.len() >= 2 {
            let head = match &syl[..2] {
                "zh" if self.has(ZH_Z) => Some("z"),
                "ch" if self.has(CH_C) => Some("c"),
                "sh" if self.has(SH_S) => Some("s"),
                _ => None,
            };
            if let Some(h) = head {
                buf[..h.len()].copy_from_slice(h.as_bytes());
                buf[h.len()..h.len() + b.len() - 2].copy_from_slice(&b[2..]);
                return Some(h.len() + b.len() - 2);
            }
        }
        if !b.is_empty() {
            let one = match b[0] {
                b'l' if self.has(N_L) => Some("n"),
                b'r' if self.has(L_R) => Some("l"),
                b'h' if self.has(F_H) => Some("f"),
                _ => None,
            };
            if let Some(h) = one {
                buf[..h.len()].copy_from_slice(h.as_bytes());
                buf[h.len()..h.len() + b.len() - 1].copy_from_slice(&b[1..]);
                return Some(h.len() + b.len() - 1);
            }
        }
        for (tail, bit, base) in [
            (&b"iang"[..], IAN_IANG, &b"ian"[..]),
            (&b"uang"[..], UAN_UANG, &b"uan"[..]),
            (&b"ang"[..], AN_ANG, &b"an"[..]),
            (&b"eng"[..], EN_ENG, &b"en"[..]),
            (&b"ing"[..], IN_ING, &b"in"[..]),
        ] {
            if self.has(bit) && b.ends_with(tail) && b.len() >= tail.len() && ok_tail(b, tail) {
                let keep = b.len() - tail.len();
                buf[..keep].copy_from_slice(&b[..keep]);
                buf[keep..keep + base.len()].copy_from_slice(base);
                return Some(keep + base.len());
            }
        }
        None
    }

    /// 折叠到不动点，写入 buf，返回折叠后的长度（音节 ≤6；超 16 字节的
    /// 非音节串返回 usize::MAX 哨兵，调用方按长度比较自然判不等）。
    /// 供 syl_eq 与 dict::fuzzy_partial（末音节模糊前缀判定）使用。
    pub(crate) fn fold_into(self, syl: &str, buf: &mut [u8; 16]) -> usize {
        let b = syl.as_bytes();
        if b.len() > buf.len() {
            return usize::MAX;
        }
        buf[..b.len()].copy_from_slice(b);
        let mut len = b.len();
        for _ in 0..4 {
            let mut tmp = [0u8; 16];
            let s = match std::str::from_utf8(&buf[..len]) {
                Ok(s) => s,
                Err(_) => break,
            };
            match self.fold_step(s, &mut tmp) {
                Some(n) => {
                    buf[..n].copy_from_slice(&tmp[..n]);
                    len = n;
                }
                None => break,
            }
        }
        len
    }

    /// 模糊等价（零分配）：折叠不动点后全等。精确相等快速路径先行。
    pub fn syl_eq(self, a: &str, b: &str) -> bool {
        if a == b {
            return true;
        }
        if !self.on() {
            return false;
        }
        if a.len() > 6 || b.len() > 6 {
            // 音节比较只对 ≤6 字节（SYLLABLES 最长）有意义；超长串是整串
            // flat 误入（P0 回归点），判不等。
            return false;
        }
        let mut ba = [0u8; 16];
        let mut bb = [0u8; 16];
        let la = self.fold_into(a, &mut ba);
        let lb = self.fold_into(b, &mut bb);
        la == lb && &ba[..la] == &bb[..lb]
    }

    /// 输入音节（含自身）的等价变体回调：每项均为合法音节（桶查找用）。
    /// BFS 到不动点，与 syl_eq 折叠语义一致；去重靠 visited 线性扫描（≤8 项）。
    pub fn for_variants(&self, syl: &str, f: &mut dyn FnMut(&str)) {
        if syl.len() > 6 {
            // 超长串不可能是单音节（SYLLABLES 最长 6 字节）。engine 会把
            // 整串 flat（可达 64 字节）经 is_syllable_compat 传到这里，曾
            // 把超长输入拷进 [0u8;16] 队列槽越界 panic（P0，实测 20 字节
            // 整串 "jintiantianqihenhaoa" + zh-z 开即崩）。
            return;
        }
        if !self.on() {
            if crate::syllables::is_syllable(syl) {
                f(syl);
            }
            return;
        }
        let mut seen: [[u8; 16]; 16] = [[0; 16]; 16];
        let mut lens: [usize; 16] = [0; 16];
        let mut n = 0usize;
        let mut queue: [[u8; 16]; 16] = [[0; 16]; 16];
        let mut qlen: [usize; 16] = [0; 16];
        // 自身入队
        queue[0][..syl.len()].copy_from_slice(syl.as_bytes());
        qlen[0] = syl.len();
        let mut qn = 1usize;
        while qn > 0 {
            qn -= 1;
            // 先拷出队列槽（s 借本地数组，后续入队可变借用 queue）
            let mut cur = [0u8; 16];
            let clen = qlen[qn];
            cur[..clen].copy_from_slice(&queue[qn][..clen]);
            let s = std::str::from_utf8(&cur[..clen]).unwrap_or("");
            // **所有**出队串都进 seen（含非音节中间态）——只标音节会让
            // s↔sh 这类非音节对无限互推（实测 sh-s 组开时 diagnose 挂死）
            if seen_contains(&seen, &lens, n, &cur, clen) {
                continue;
            }
            if n >= 15 {
                break; // 变体已收满（实际 ≤8），停机保证
            }
            seen[n][..clen].copy_from_slice(&cur[..clen]);
            lens[n] = clen;
            n += 1;
            if crate::syllables::is_syllable(s) {
                f(s);
            }
            // 单步展开入队：头（可多出，l 属 n-l 又属 l-r）、尾各至多半边
            // （互不排斥——shan 的变体 sang 需要头 sh→s 与尾 an→ang 都可达）
            let mut enqueue = |item: &[u8], t: usize| {
                if !seen_contains(&seen, &lens, n, item, t) && qn < 15 {
                    queue[qn][..t].copy_from_slice(item);
                    qlen[qn] = t;
                    qn += 1;
                }
            };
            self.head_steps(s, &mut enqueue);
            let mut tmp = [0u8; 16];
            if let Some(t) = self.tail_step(s, &mut tmp) {
                enqueue(&tmp[..t], t);
            }
        }
    }

    /// 该输入前缀是否存在等价的合法音节（seg_starts 用；自身先行）。
    pub fn is_syllable_compat(self, syl: &str) -> bool {
        if crate::syllables::is_syllable(syl) {
            return true;
        }
        if !self.on() || syl.len() > 6 {
            // 超 6 字节的整串（engine 拿 p.flat 整个判「是否单音节」）不可
            // 能是任何音节的等价形，直接判否（P0 回归点）。
            return false;
        }
        let mut hit = false;
        self.for_variants(syl, &mut |_| hit = true);
        hit
    }
}

fn seen_contains(seen: &[[u8; 16]; 16], lens: &[usize; 16], n: usize, item: &[u8], len: usize) -> bool {
    seen[..n]
        .iter()
        .zip(lens[..n].iter())
        .any(|(s, l)| *l == len && &s[..*l] == &item[..len])
}

/// 尾变换守卫：tail 之前的字符是 i/u 时，实际韵母是 ian/uan 系（iang/uang），
/// 归长尾组管——短尾组（an-ang 等）不得吞并（xiang ≢ xian 除非 ian-iang 开）。
/// tail 覆盖整串（ang 本身）时无前驱字符，放行。
fn ok_tail(b: &[u8], tail: &[u8]) -> bool {
    let idx = b.len() - tail.len();
    idx == 0 || (b[idx - 1] != b'i' && b[idx - 1] != b'u')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syllables::is_syllable;

    fn variants(f: Fuzzy, syl: &str) -> Vec<String> {
        let mut out = Vec::new();
        f.for_variants(syl, &mut |v| out.push(v.to_string()));
        out
    }

    #[test]
    fn off_is_exact() {
        let f = Fuzzy::off();
        assert!(!f.on());
        assert!(f.syl_eq("shi", "shi"));
        assert!(!f.syl_eq("shi", "si"));
        // 关闭时变体集合 = 自身
        assert_eq!(variants(f, "shi"), vec!["shi".to_string()]);
    }

    #[test]
    fn initial_groups() {
        let f = Fuzzy(ZH_Z | SH_S | N_L | L_R | F_H);
        assert!(f.syl_eq("si", "shi"));
        assert!(f.syl_eq("shi", "si"));
        assert!(f.syl_eq("za", "zha"));
        assert!(f.syl_eq("nan", "lan"));
        // n-l 与 l-r 同开：r/n 经不动点互通
        assert!(f.syl_eq("ran", "nan"));
        assert!(f.syl_eq("ran", "lan"));
        // f-h
        assert!(f.syl_eq("hao", "fao"));
        // 折叠方向不对称无妨：双侧都折叠
        assert!(f.syl_eq("fuan", "huan"));
        // 不相关的组不开
        assert!(!f.syl_eq("an", "ang"));
        // ch-c 独立
        assert!(!f.syl_eq("cha", "ca"), "ch-c 未开不得等价");
        let f2 = Fuzzy(CH_C);
        assert!(f2.syl_eq("cha", "ca"));
        assert!(f2.syl_eq("can", "chan"));
    }

    #[test]
    fn final_groups() {
        let f = Fuzzy(AN_ANG | EN_ENG | IN_ING);
        assert!(f.syl_eq("an", "ang"));
        assert!(f.syl_eq("shan", "shang"));
        assert!(f.syl_eq("zen", "zeng"));
        assert!(f.syl_eq("lin", "ling"));
        assert!(!f.syl_eq("ian", "iang"));
        let f2 = Fuzzy(IAN_IANG | UAN_UANG);
        assert!(f2.syl_eq("lian", "liang"));
        // duang 不在音节表，等价比较仍成立（比较不校验表）
        assert!(f2.syl_eq("duan", "duang"));
    }

    #[test]
    fn variants_match_fold_semantics() {
        let f = Fuzzy::all();
        // shan 的变体：shan、san（sh→s）、shang（an→ang）、sang（交叉）
        let v = variants(f, "shan");
        for expect in ["shan", "san", "shang", "sang"] {
            assert!(v.iter().any(|x| x == expect), "shan 变体缺 {expect}: {v:?}");
        }
        // 全部变体都是合法音节
        assert!(v.iter().all(|x| is_syllable(x)));
        // si 的变体含 shi
        let v = variants(f, "si");
        assert!(v.contains(&"shi".to_string()), "{v:?}");
        // nan：n→l 与链式 l→r（n-l、l-r 同开）
        let v = variants(Fuzzy(N_L | L_R), "nan");
        assert!(v.contains(&"lan".to_string()) && v.contains(&"ran".to_string()), "{v:?}");
    }

    #[test]
    fn fold_is_directional_no_oscillation() {
        // 回归：fold 曾复用双向变体步，an→ang→an 振荡致等价误判
        let f = Fuzzy(AN_ANG);
        assert!(f.syl_eq("an", "ang"));
        assert!(f.syl_eq("ang", "an"));
        assert!(f.syl_eq("shan", "shang"));
        assert!(!Fuzzy(0).syl_eq("an", "ang"));
        let f2 = Fuzzy(IN_ING | EN_ENG);
        assert!(f2.syl_eq("in", "ing"));
        assert!(f2.syl_eq("en", "eng"));
        assert!(!f2.syl_eq("an", "ang"), "未开的组不得等价");
    }

    #[test]
    fn compat_gate() {
        let f = Fuzzy(SH_S);
        assert!(f.is_syllable_compat("si"));
        assert!(f.is_syllable_compat("shi"));
        assert!(!f.is_syllable_compat("zz"));
        assert!(Fuzzy::off().is_syllable_compat("shi"));
        assert!(!Fuzzy::off().is_syllable_compat("zz"));
    }

    #[test]
    fn oversize_input_no_panic() {
        // P0 回归：engine 将整串 flat（远超 16 字节）传入 is_syllable_compat，
        // 曾在 queue[0][..len] 越界写 panic（实测 20 字节 "jintiantianqihenhaoa"
        // + zh-z 开即崩）。
        let long = "jintiantianqihenhaoa";
        let f = Fuzzy::all();
        assert!(!f.is_syllable_compat(long));
        assert!(!f.syl_eq(long, "jintianqi"));
        assert!(!f.syl_eq("zhhuang", "zhuan"), "超 6 字节串不参与模糊等价");
        let mut buf = [0u8; 16];
        assert_eq!(f.fold_into(long, &mut buf), usize::MAX);
        let mut got = Vec::new();
        f.for_variants(long, &mut |v| got.push(v.to_string()));
        assert!(got.is_empty());
        // BFS 链式生长（z→zh 与 an→ang 交替）的中间态全部 ≤7 字节，不越界
        let mut got = Vec::new();
        f.for_variants("zanan", &mut |v| got.push(v.to_string()));
        assert!(got.is_empty(), "非音节串不该产出变体: {got:?}");
        // 6 字节边界行为不变
        assert!(f.is_syllable_compat("zhuang"));
        assert!(f.syl_eq("zhuang", "zuang"), "zh-z 开时 zhuang≡zuang");
        assert!(Fuzzy::off().is_syllable_compat("zhuang"));
    }

    #[test]
    fn parse_spec() {
        let mut w = Vec::new();
        assert_eq!(Fuzzy::parse("", &mut w), Fuzzy::off());
        assert_eq!(Fuzzy::parse("all", &mut w), Fuzzy::all());
        assert_eq!(Fuzzy::parse("全部", &mut w), Fuzzy::all());
        let f = Fuzzy::parse("zh-z, n-l , an-ang", &mut w);
        assert_eq!(f.0, ZH_Z | N_L | AN_ANG);
        assert!(w.is_empty());
        let f = Fuzzy::parse("zh-z,bogus", &mut w);
        assert_eq!(f.0, ZH_Z);
        assert_eq!(w.len(), 1, "未知组应告警: {w:?}");
    }
}
