//! N3（AI_RESEARCH T§4，A6 C2EC / A9 Decopy / A5 Simple-CSC 思想）:
//! 语音整理结果的"先检后纠"门。
//!
//! 背景：语音整理结果 addon 拿到即上屏、用户没有确认环节——同音错字是
//! 唯一没有兜底的缺口（整句增强候选有显式选择确认，不在此列）。
//!
//! - **检**（纯规则，零 LLM）：词典词面覆盖率。server 启动时从词库
//!   （≥2 字词）建词面集合，对文本 CJK 段做贪心最长匹配；CJK ≥8 字且
//!   覆盖率 <0.75 判为可疑段落（注：专名/新词会拉低覆盖率，误报由
//!   "纠"侧接受条件兜住）。
//! - **纠**（LLM，A5 Simple-CSC 输出形式）：只对可疑段落发起一次纠错
//!   调用——只输出纠正文本/无错原样。接受条件全过才用：长度比 [0.8,1.2]、
//!   改动 ≤min(4字,25%)、词面覆盖率**严格**提升、无 AI 拒答串；任一
//!   不过保留原文。
//!
//! 红线 = 绝不自作主张改错：同音纠错方向正确时覆盖率才会提升，模型
//! 无端改写（含把对的改成错的、自我扩写缩写）都会被覆盖率/差分门拒绝。
//! 默认关（LINGXI_VOICE_POST_FIX=1 开启，词面集合仅开启时构建）。

use std::collections::HashSet;

pub struct Checker {
    /// 词面集合（≥2 字词；借用词库常驻内容，零拷贝）。
    words: HashSet<&'static str>,
}

/// CJK 判定（与 enhance.rs 同表：统一汉字+扩展 A/兼容+扩展 B+）。
fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x4E00..=0x9FFF    // CJK 统一汉字
        | 0x3400..=0x4DBF  // 扩展 A
        | 0xF900..=0xFAFF  // 兼容汉字
        | 0x20000..=0x2A6DF // 扩展 B+
    )
}

impl Checker {
    /// 从词库构建词面集合。单字不收：常用单字几乎都是词库条目，
    /// 收单字会让覆盖率恒近 1.0、检测失效。仅开启时调用（约几十 MB 指针表）。
    pub fn from_engine(engine: &lingxi_core::Engine) -> Checker {
        let mut words = HashSet::new();
        for entries in engine.dict().by_first.values() {
            for e in entries {
                if e.word.chars().count() >= 2 {
                    words.insert(e.word);
                }
            }
        }
        Checker { words }
    }

    /// 词面条数（部署日志/自检用）。
    pub fn words_len(&self) -> usize {
        self.words.len()
    }

    /// 检：CJK ≥8 字且词面覆盖率 <0.75 判为可疑（阈值：正常中文句子
    /// 实测 ≥0.85；混入同音错字按错字数下降）。短文本样本太少不做。
    pub fn needs_check(&self, text: &str) -> bool {
        let cjk = text.chars().filter(|&c| is_cjk(c)).count();
        cjk >= 8 && self.coverage(text) < 0.75
    }

    /// 词面覆盖率 = CJK 段内贪心最长匹配命中字符数 / 总 CJK 字符数。
    /// 词面集合只收 ≥2 字词；窗口上界 8 字（词库词长分布的上界足够）。
    pub fn coverage(&self, text: &str) -> f64 {
        let chars: Vec<char> = text.chars().collect();
        let mut total = 0usize;
        let mut matched = 0usize;
        let mut i = 0usize;
        const MAX_WORD_CHARS: usize = 8;
        while i < chars.len() {
            if !is_cjk(chars[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < chars.len() && is_cjk(chars[i]) {
                i += 1;
            }
            let seg = &chars[start..i];
            total += seg.len();
            let mut j = 0usize;
            while j < seg.len() {
                let mut hit = 0usize;
                let take_max = MAX_WORD_CHARS.min(seg.len() - j);
                for l in (2..=take_max).rev() {
                    let s: String = seg[j..j + l].iter().collect();
                    if self.words.contains(s.as_str()) {
                        hit = l;
                        break;
                    }
                }
                if hit > 0 {
                    matched += hit;
                    j += hit;
                } else {
                    j += 1;
                }
            }
        }
        if total == 0 {
            return 1.0;
        }
        matched as f64 / total as f64
    }

    /// 纠：可疑段落走一次 LLM 纠错（与整理同一条兜底链），接受条件全过
    /// 才返回 Some(纠正文本)；None = 保留原文（不可疑/LLM 关/传输失败/
    /// 任一接受条件不过——调用方语义统一为"原文可用"）。
    pub fn fix(&self, cfg: &crate::voice::Config, text: &str) -> Option<String> {
        if !self.needs_check(text) {
            return None;
        }
        let cjk = text.chars().filter(|&c| is_cjk(c)).count();
        let cov = self.coverage(text);
        eprintln!(
            "lingxi-server: [postfix] 可疑段落（CJK {cjk} 字，覆盖率 {cov:.2}）→ LLM 纠错"
        );
        if cfg.llm_disabled {
            eprintln!("lingxi-server: [postfix] LLM 已关闭，保留原文");
            return None;
        }
        let messages = serde_json::json!([
            {"role": "system", "content": FIX_SYSTEM_PROMPT},
            {"role": "user", "content": build_fix_prompt(text)},
        ]);
        // 封顶 4096 与 voice::cleanup 同口径——1024 会把长段落（>480 字）
        // 的纠错截短，validate 长度比虽然会挡回原文，但调用白打（2026-12-09）。
        let max_tokens = (text.chars().count() as u64 * 2 + 64).max(256).min(4096);
        let content = crate::voice::llm_chat_chain(cfg, &messages, max_tokens)?;
        match self.validate(text, &content) {
            Some(t) => {
                // 语音文本不落盘——本门也过语音整理结果，日志只记字数
                eprintln!("lingxi-server: [postfix] 已纠（{} 字）", t.chars().count());
                Some(t)
            }
            None => {
                eprintln!("lingxi-server: [postfix] 纠错未过接受条件，保留原文");
                None
            }
        }
    }

    /// 接受条件（全过才 Some）：非空、长度比 [0.8,1.2]、改动 ≤min(4字,25%)、
    /// 覆盖率严格提升、无 AI 拒答串。差分按位置对齐（长度差计入改动数）。
    fn validate(&self, orig: &str, output: &str) -> Option<String> {
        let t = crate::voice::strip_llm_noise(output);
        if t.is_empty() {
            return None;
        }
        for bad in ["抱歉", "无法", "作为 AI", "作为AI", "我不能", "以下是纠错"] {
            if t.contains(bad) && !orig.contains(bad) {
                return None;
            }
        }
        let a: Vec<char> = orig.chars().collect();
        let b: Vec<char> = t.chars().collect();
        if (b.len() as f64) < (a.len() as f64) * 0.8
            || (b.len() as f64) > (a.len() as f64) * 1.2
        {
            return None;
        }
        let mut diff = a.len().abs_diff(b.len());
        for (x, y) in a.iter().zip(b.iter()) {
            if x != y {
                diff += 1;
            }
        }
        if diff > 4.min(a.len() / 4).max(1) {
            return None;
        }
        let cov_old = self.coverage(orig);
        let cov_new = self.coverage(&t);
        if cov_new <= cov_old {
            return None;
        }
        Some(t)
    }
}

/// A5 Simple-CSC 输出形式：免训练免 prompt 工程，直接改写只输出结果。
pub const FIX_SYSTEM_PROMPT: &str = "你是中文纠错助手。用户给出一段可能含有同音错别字的文本。\
你只输出纠正后的文本：没有错误就原样输出；不要解释、不要任何前后缀、不要重复指令。";

pub fn build_fix_prompt(text: &str) -> String {
    format!(
        "文本：\n{text}\n\n请检查其中的同音错别字并输出纠正后的文本；没有错误就原样输出。"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingxi_core::dict::{DictEntry, Dictionary};
    use lingxi_core::Engine;

    /// 小词库引擎：只含测试词面。
    fn engine() -> Engine {
        let mut by_first: std::collections::HashMap<&'static str, Vec<DictEntry>> =
            std::collections::HashMap::new();
        let mut total = 0usize;
        let mut weight_sum = 0f64;
        for (word, py) in [
            ("今天", "jin tian"),
            ("天气", "tian qi"),
            ("很好", "hen hao"),
            ("开会", "kai hui"),
            ("讨论", "tao lun"),
            ("新功能", "xin gong neng"),
            ("公园", "gong yuan"),
            ("散步", "san bu"),
        ] {
            let first = py.split(' ').next().unwrap().to_string();
            let leaked: &'static str = Box::leak(word.to_string().into_boxed_str());
            let leaked_py: &'static str = Box::leak(py.to_string().into_boxed_str());
            let e = DictEntry::new(leaked, leaked_py, 100.0);
            weight_sum += e.weight;
            total += 1;
            let key: &'static str = Box::leak(first.into_boxed_str());
            by_first.entry(key).or_default().push(e);
        }
        Engine::from_dict(Dictionary { by_first, total, weight_sum })
    }

    #[test]
    fn coverage_discriminates_clean_vs_garbled() {
        let chk = Checker::from_engine(&engine());
        // 通顺句（词面基本都在库里）高覆盖
        let clean = "今天天气很好我们去公园散步";
        assert!(chk.coverage(clean) >= 0.75, "{} = {}", clean, chk.coverage(clean));
        assert!(!chk.needs_check(clean), "通顺句不应判可疑");
        // 同音错字混入（公원→工猿、天氣→田齐）覆盖率显著下降
        let garbled = "今天田齐很好我们去工猿散布完";
        assert!(chk.coverage(garbled) < 0.75, "{} = {}", garbled, chk.coverage(garbled));
        // 短文本不检（样本太少）
        let short_garbled = "工猿散布";
        assert!(!chk.needs_check(short_garbled), "CJK<8 字不检");
    }

    #[test]
    fn validate_gate_rejects_harm_and_accepts_homophone_fix() {
        let chk = Checker::from_engine(&engine());
        // 17 字（25% 限 = 4 处改动）：合法同音纠错 4 处（覆盖严格提升）→ 接受
        let orig = "今天田齐很好我们去工猿散步看看风景";
        let fixed = "今天天气很好我们去公园散步看看风景";
        assert_eq!(chk.validate(orig, fixed).as_deref(), Some(fixed));
        // 原样输出 → 覆盖率未提升 → 拒（门拒绝无操作，杜绝无意义改写）
        assert_eq!(chk.validate(orig, orig), None);
        // 短文本（13 字）改动限 min(4,13/4)=3 处：4 处纠错按 25% 拒
        let short_orig = "今天田齐很好我们去工猿散步";
        let short_fixed = "今天天气很好我们去公园散步";
        assert_eq!(chk.validate(short_orig, short_fixed), None, "25% 差分门对短文本生效");
        // 改动超 min(4字,25%)（17 字限 4 处，这里改 5 处）→ 拒
        assert_eq!(chk.validate(orig, "今天天气真好我们发现工猿散步看看风景"), None);
        // 长度比超 [0.8,1.2] → 拒
        assert_eq!(chk.validate(orig, "今天天气很好"), None);
        // AI 拒答话术 → 拒
        assert_eq!(chk.validate(orig, "抱歉，我无法纠错。"), None);
    }
}
