pub mod config;
pub mod dict;
pub mod engine;
pub mod fuzzy;
pub mod pinyin;
pub mod shuangpin;
pub mod syllables;

pub use engine::{Candidate, Engine, PrefixCandidate};

/// M1 验收用例（docs/history/HANDOVER.md，git 历史，验收标准 #2）：输入 → 第一名候选。
/// 单一来源：`tests/m1_acceptance.rs` 与 `lingxi-server --check`（§3.4 安装
/// 自检）共用。前 12 条为 M1 原始用例；后 3 条为 2026-11 音节表修复回归
/// （üe 的 v 形：略/掠夺/虐待此前完全不可达）；最后 1 条为 R9/#9 撇号
/// 分音节钉子（xi'an=西安，强制切分阻断 xian→先）。
pub const M1_CASES: &[(&str, &str)] = &[
    ("nihao", "你好"),
    ("zhongguo", "中国"),
    ("women", "我们"),
    ("shenme", "什么"),
    ("zenme", "怎么"),
    ("zhidao", "知道"),
    ("keyi", "可以"),
    ("haode", "好的"),
    ("xianzai", "现在"),
    ("yinggai", "应该"),
    ("lv", "绿"),
    ("shijian", "时间"),
    ("lve", "略"),
    ("lveduo", "掠夺"),
    ("nvedai", "虐待"),
    ("xi'an", "西安"),
];
