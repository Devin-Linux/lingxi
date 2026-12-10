//! A20 中英混输（2026-12-06）：英文词表加载与前缀补全。
//!
//! 词表 en_words.tsv（词库目录，`scripts/dict_tools/make_en_words.py` 从系统
//! 词典生成；缺失 = 静默禁用，不构成硬依赖）：`word<TAB>rank`，rank 越小越
//! 常用（cracklib 常用词在前、american-english 全量在后）。
//!
//! 门控纪律（A20 定案）：**整串无任何中文候选时才参与**——打 "he" 有中文
//! （和）不出英文；"helo"/"hello" 拼音不可切分、词库零命中，此时英文补全
//! （+原文候选首位）接管。中文优先序不受影响（补全发生在中文层为空之后）。
//!
//! 结构：按首字母分桶的线性桶（8.2 万词 → 每桶均千级），前缀查询亚毫秒；
//! 进程单例 OnceLock，main 启动加载一次（热路径零锁——表不可变）。

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

pub struct EnDict {
    /// 首字母 → (词, rank) 按 rank 升序。
    buckets: HashMap<char, Vec<(String, u64)>>,
    total: usize,
}

impl EnDict {
    pub fn load(path: &Path) -> EnDict {
        let Ok(content) = std::fs::read_to_string(path) else {
            return EnDict { buckets: HashMap::new(), total: 0 };
        };
        let mut buckets: HashMap<char, Vec<(String, u64)>> = HashMap::new();
        let mut total = 0usize;
        for line in content.lines() {
            let mut parts = line.split('\t');
            let (Some(w), Some(r)) = (parts.next(), parts.next()) else {
                continue;
            };
            let Ok(rank) = r.trim().parse::<u64>() else {
                continue;
            };
            let Some(c) = w.chars().next() else { continue };
            if !c.is_ascii_lowercase() {
                continue;
            }
            buckets.entry(c).or_default().push((w.to_string(), rank));
            total += 1;
        }
        for v in buckets.values_mut() {
            v.sort_by_key(|(_, r)| *r);
        }
        EnDict { buckets, total }
    }

    pub fn is_empty(&self) -> bool {
        self.total == 0
    }

    /// 前缀补全：rank（常用度）升序的匹配词列表。
    pub fn lookup(&self, prefix: &str, limit: usize) -> Vec<String> {
        let mut out = Vec::new();
        if prefix.is_empty() {
            return out;
        }
        let Some(c) = prefix.chars().next() else { return out };
        if let Some(v) = self.buckets.get(&c) {
            for (w, _) in v {
                if w.starts_with(prefix) {
                    out.push(w.clone());
                    if out.len() >= limit {
                        break;
                    }
                }
            }
        }
        out
    }
}

static EN: OnceLock<EnDict> = OnceLock::new();

/// 进程单例：词库目录 en_words.tsv（main 启动时 init；未 init 的进程
/// ——协议测试/CLI——恒空表，lookup 恒空）。
pub fn global() -> &'static EnDict {
    EN.get_or_init(|| {
        let p = lingxi_core::config::dict_dir().join("en_words.tsv");
        let d = EnDict::load(&p);
        if d.is_empty() {
            eprintln!("lingxi-server: 英文词表缺失（{}），中英混输禁用", p.display());
        } else {
            eprintln!("lingxi-server: 英文词表 {} 词（{}）", d.total, p.display());
        }
        d
    })
}

/// input 是否为纯小写字母串（英文补全门控的前置条件；buffer 侧已保证小写）。
pub fn is_plain_ascii_letters(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase())
}
