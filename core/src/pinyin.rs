//! S2 语音拼音引导纠错（AI_RESEARCH S U4/R6，ROADMAP §3.0.1 S2）:
//! 词库字表反查——把转写文本标注逐字读音，供整理 LLM 纠同音错字。
//!
//! 原理：whisper 的同音错字**读音是对的**（声学模型听到的就是那个音），
//! 对转写文本逐字反查拼音 ≈ 拿到声学拼音真值；整理 LLM 拿到
//! "公源(gong yuan) + 上文" 即可按读音挑对"公园"。读音集合来自词库单字
//! 条目（字表），零新依赖；多音字列出全部读音，由 LLM 按上下文取用。
//! 字表读音覆盖不全（生僻音）时该字无注音——静默缺省，不阻塞纠错。

use crate::dict::Dictionary;
use std::collections::HashMap;

#[derive(Default)]
pub struct PinyinTable {
    /// CJK 字 → 全部词库读音（升序去重）。
    by_char: HashMap<char, Vec<&'static str>>,
}

impl PinyinTable {
    /// 从词库构建：遍历全部单字条目收集读音。词库量级 ~65 万条，
    /// 一次 ~20ms——语音整理路径（分钟级频率、秒级预算）按需构建即可，
    /// 不做常驻缓存。
    pub fn from_dict(dict: &Dictionary) -> PinyinTable {
        let mut by_char: HashMap<char, Vec<&'static str>> = HashMap::new();
        for entries in dict.by_first.values() {
            for e in entries {
                if e.n_syl != 1 {
                    continue;
                }
                let mut chars = e.word.chars();
                let (Some(c), None) = (chars.next(), chars.next()) else {
                    continue;
                };
                let syl = e.py; // &'static，单音节无空格
                let v = by_char.entry(c).or_default();
                if !v.iter().any(|x| *x == syl) {
                    v.push(syl);
                }
            }
        }
        for v in by_char.values_mut() {
            v.sort_unstable();
            v.dedup();
        }
        PinyinTable { by_char }
    }

    /// 文本逐字读音标注：CJK 字 → `字 读音1|读音2`，非 CJK（英文/数字/
    /// 空格/标点）跳过。文本无任何可标注字 → None（prompt 不加注音段，
    /// 与旧版逐字节一致）。
    pub fn annotate(&self, text: &str) -> Option<String> {
        let mut out = String::new();
        for c in text.chars() {
            if let Some(rs) = self.by_char.get(&c) {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push(c);
                out.push(' ');
                out.push_str(&rs.join("|"));
            }
        }
        (!out.is_empty()).then_some(out)
    }

    /// 仅供本模块单测断言表规模（生产路径不使用）。
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.by_char.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict::{DictEntry, Dictionary};
    use std::collections::HashMap;

    fn dict(entries: &[(&'static str, &'static str, f64)]) -> Dictionary {
        let mut by_first: HashMap<&'static str, Vec<DictEntry>> = HashMap::new();
        let mut weight_sum = 0.0;
        for &(w, p, wt) in entries {
            let first = p.split(' ').next().unwrap();
            weight_sum += wt;
            by_first.entry(first).or_default().push(DictEntry::new(w, p, wt));
        }
        Dictionary { by_first, total: entries.len(), weight_sum }
    }

    #[test]
    fn annotate_marks_chars_with_all_readings() {
        let t = PinyinTable::from_dict(&dict(&[
            ("公", "gong", 100.0),
            ("工", "gong", 90.0),
            ("共", "gong", 50.0),
            ("源", "yuan", 40.0),
            ("园", "yuan", 80.0),
            ("元", "yuan", 60.0),
            // 多音字：两个读音都收
            ("行", "xing", 70.0),
            ("行", "hang", 30.0),
            // 多字词条不算单字读音
            ("公园", "gong yuan", 500.0),
        ]));
        assert!(t.len() >= 7, "单字条目才入表: {}", t.len());
        let a = t.annotate("公源").unwrap();
        assert_eq!(a, "公 gong 源 yuan");
        // 多音字列出全部读音（升序）
        let a = t.annotate("行").unwrap();
        assert_eq!(a, "行 hang|xing");
        // 非 CJK（英文/数字/空格）跳过；字典外汉字静默缺省
        let a = t.annotate("用 python 打公源 3 遍").unwrap();
        assert_eq!(a, "公 gong 源 yuan");
        // 无任何可标注字 → None（prompt 不加注音段）
        assert_eq!(t.annotate("hello world 123"), None);
        assert_eq!(t.annotate(""), None);
    }

    #[test]
    fn table_reads_only_single_char_entries() {
        // 多字词条（公园 gong yuan）不得贡献"公 yuan"之类的假读音
        let t = PinyinTable::from_dict(&dict(&[
            ("公园", "gong yuan", 500.0),
            ("公", "gong", 100.0),
        ]));
        assert_eq!(t.len(), 1);
        assert_eq!(t.annotate("公"), Some("公 gong".into()));
        assert_eq!(t.annotate("园"), None);
    }
}
