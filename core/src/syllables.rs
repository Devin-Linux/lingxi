/// 无声调汉语拼音音节表（426 个），v 表示 ü。
///
/// 2026-11 修复：词库按 Rime 惯例把 üe 写作 v 形（略=lve、虐=nve，共 201 词），
/// 原表误为 nue/lue 且词库无该拼写，导致这些词全部不可达、输入被拆成
/// 垃圾候选（nvedai→女额带）。同时补上词库实际使用的罕用音节：
/// kei(剋) yai(厓) nun(嫩) nia(娘) pia(啪) biang(𰻝) cei(𤭢) sei(塞) fiao(覅)。
/// 词库噪声拼写（lvan=luan 误拼、junding 未拆词、fong/wong/eh 非拼音）
/// 故意不收——收录会让错误拼写生效。
pub const SYLLABLES: &[&str] = &[
    "a", "ai", "an", "ang", "ao", "e", "ei", "en", "eng", "er",
    "o", "ou",
    "ba", "bai", "ban", "bang", "bao", "bei", "ben", "beng", "bi", "bian",
    "biang", "biao", "bie", "bin", "bing", "bo", "bu",
    "ca", "cai", "can", "cang", "cao", "ce", "cei", "cen", "ceng", "cha",
    "chai", "chan", "chang", "chao", "che", "chen", "cheng", "chi", "chong",
    "chou", "chu", "chua", "chuai", "chuan", "chuang", "chui", "chun", "chuo",
    "ci", "cong", "cou", "cu", "cuan", "cui", "cun", "cuo",
    "da", "dai", "dan", "dang", "dao", "de", "dei", "den", "deng", "di",
    "dia", "dian", "diao", "die", "ding", "diu", "dong", "dou", "du", "duan",
    "dui", "dun", "duo",
    "fa", "fan", "fang", "fei", "fen", "feng", "fiao", "fo", "fou", "fu",
    "ga", "gai", "gan", "gang", "gao", "ge", "gei", "gen", "geng", "gong",
    "gou", "gu", "gua", "guai", "guan", "guang", "gui", "gun", "guo",
    "ha", "hai", "han", "hang", "hao", "he", "hei", "hen", "heng", "hong",
    "hou", "hu", "hua", "huai", "huan", "huang", "hui", "hun", "huo",
    "ji", "jia", "jian", "jiang", "jiao", "jie", "jin", "jing", "jiong",
    "jiu", "ju", "juan", "jue", "jun",
    "ka", "kai", "kan", "kang", "kao", "ke", "kei", "ken", "keng", "kong",
    "kou", "ku", "kua", "kuai", "kuan", "kuang", "kui", "kun", "kuo",
    "la", "lai", "lan", "lang", "lao", "le", "lei", "leng", "li", "lia",
    "lian", "liang", "liao", "lie", "lin", "ling", "liu", "lo", "long",
    "lou", "lu", "luan", "lue", "lun", "luo", "lv", "lve",
    "ma", "mai", "man", "mang", "mao", "me", "mei", "men", "meng", "mi",
    "mian", "miao", "mie", "min", "ming", "miu", "mo", "mou", "mu",
    "na", "nai", "nan", "nang", "nao", "ne", "nei", "nen", "neng", "ni",
    "nia", "nian", "niang", "niao", "nie", "nin", "ning", "niu", "nong",
    "nou", "nu", "nun", "nuan", "nue", "nuo", "nv", "nve",
    "pa", "pai", "pan", "pang", "pao", "pei", "pen", "peng", "pi", "pia",
    "pian",
    "piao", "pie", "pin", "ping", "po", "pou", "pu",
    "qi", "qia", "qian", "qiang", "qiao", "qie", "qin", "qing", "qiong",
    "qiu", "qu", "quan", "que", "qun",
    "ran", "rang", "rao", "re", "ren", "reng", "ri", "rong", "rou", "ru",
    "rua", "ruan", "rui", "run", "ruo",
    "sa", "sai", "san", "sang", "sao", "se", "sei", "sen", "seng", "sha",
    "shai", "shan", "shang", "shao", "she", "shei", "shen", "sheng", "shi",
    "shou",
    "shu", "shua", "shuai", "shuan", "shuang", "shui", "shun", "shuo", "si",
    "song", "sou", "su", "suan", "sui", "sun", "suo",
    "ta", "tai", "tan", "tang", "tao", "te", "tei", "teng", "ti", "tian",
    "tiao", "tie", "ting", "tong", "tou", "tu", "tuan", "tui", "tun", "tuo",
    "wa", "wai", "wan", "wang", "wei", "wen", "weng", "wo", "wu",
    "xi", "xia", "xian", "xiang", "xiao", "xie", "xin", "xing", "xiong",
    "xiu", "xu", "xuan", "xue", "xun",
    "ya", "yai", "yan", "yang", "yao", "ye", "yi", "yin", "ying", "yo",
    "yong", "you", "yu", "yuan", "yue", "yun",
    "za", "zai", "zan", "zang", "zao", "ze", "zei", "zen", "zeng", "zha",
    "zhai", "zhan", "zhang", "zhao", "zhe", "zhei", "zhen", "zheng", "zhi",
    "zhong", "zhou", "zhu", "zhua", "zhuai", "zhuan", "zhuang", "zhui",
    "zhun", "zhuo", "zi", "zong", "zou", "zu", "zuan", "zui", "zun", "zuo",
    "n", "ng", "m", "hm", "hng",
];

/// 判断一个音节是否合法。
pub fn is_syllable(s: &str) -> bool {
    SYLLABLES.contains(&s)
}

/// 返回所有以给定前缀开头的合法音节（用于末尾不完整音节）。
pub fn syllables_with_prefix(prefix: &str) -> Vec<&'static str> {
    SYLLABLES
        .iter()
        .copied()
        .filter(|s| *s != prefix && s.starts_with(prefix))
        .collect()
}

/// 将规范化输入（小写、v=ü）完整切分为音节；尾部残缺（如 "zhongg" 的 "g"）
/// 无法完整切分时返回 None。最长匹配优先的回溯，保证 "tian" 不被切成 "ti an"。
/// M3 用途：LLM prompt 的带空格拼音 + 增强条件（完整可切分、音节数）判定。
pub fn segment(input: &str) -> Option<Vec<&str>> {
    // 失败起点记忆化（#30③）：某起点判死后不再重探——无输入依赖，判死
    // 恒成立。裸回溯在长歧义拼接（wananja 类死胡同、可切分长链的稀疏
    // 解）最坏指数重扫同一后缀；记忆化压回 O(len×6)，最长优先语义不变。
    let mut dead = vec![false; input.len() + 1];
    fn go<'a>(s: &'a str, base: usize, dead: &mut [bool], out: &mut Vec<&'a str>) -> bool {
        if s.is_empty() {
            return true;
        }
        for l in (1..=6.min(s.len())).rev() {
            if !s.is_char_boundary(l) {
                continue;
            }
            if is_syllable(&s[..l]) {
                let next = base + l;
                if dead[next] {
                    continue;
                }
                out.push(&s[..l]);
                if go(&s[l..], next, dead, out) {
                    return true;
                }
                dead[next] = true;
                out.pop();
            }
        }
        false
    }
    let mut out = Vec::new();
    go(input, 0, &mut dead, &mut out).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_syllables() {
        assert!(is_syllable("zhong"));
        assert!(is_syllable("guo"));
        assert!(is_syllable("lv"));
        assert!(!is_syllable("zhongo"));
        // 2026-11 修复：üe 的 v 形拼写（词库用 lve/nve，原表误为 lue/nue）
        assert!(is_syllable("lve"));
        assert!(is_syllable("nve"));
        // 罕用音节（词库有对应词条）
        for s in ["kei", "yai", "nun", "nia", "pia", "biang", "cei", "sei", "fiao"] {
            assert!(is_syllable(s), "{s} 应为合法音节");
        }
        // 词库噪声拼写不得进表（lvan=luan 误拼、junding 未拆词）
        assert!(!is_syllable("lvan"));
        assert!(!is_syllable("junding"));
    }

    /// #30③ 失败起点记忆化：语义不变——死胡同串仍 None、可切分串仍
    /// 最长优先（xian 不拆 xi|an）、残缺尾仍 None。
    #[test]
    fn segment_memo_keeps_semantics() {
        assert_eq!(segment("wananja"), None, "死胡同串应 None");
        assert_eq!(
            segment("xianxianxian"),
            Some(vec!["xian", "xian", "xian"]),
            "长歧义链应最长优先"
        );
        assert_eq!(segment("zhongg"), None, "残缺尾应 None");
    }

    #[test]
    fn prefix_lookup() {
        let v = syllables_with_prefix("g");
        assert!(v.contains(&"guo"));
        assert!(v.contains(&"gu"));
        assert!(!v.contains(&"g")); // 排除自身
    }

    #[test]
    fn segment_full_and_partial() {
        // 最长匹配优先: tian 不切成 ti an
        assert_eq!(
            segment("jintiantianqihenhao").unwrap(),
            vec!["jin", "tian", "tian", "qi", "hen", "hao"]
        );
        assert_eq!(segment("shijian").unwrap(), vec!["shi", "jian"]);
        assert_eq!(segment("a").unwrap(), vec!["a"]);
        assert_eq!(segment("").unwrap(), Vec::<&str>::new());
        // 尾部残缺 → None（增强条件据此判定"完整可切分"）
        assert_eq!(segment("zhongg"), None);
        assert_eq!(segment("jintiantianqih"), None);
        // üe 的 v 形（2026-11 修复：此前 nvedai 会被切成 nv+e+dai）
        assert_eq!(segment("nvedai").unwrap(), vec!["nve", "dai"]);
        assert_eq!(segment("lveduo").unwrap(), vec!["lve", "duo"]);
    }

    #[test]
    fn segment_backtracks_shorter_split() {
        // "nge" 无此音节，但 "ng"+"e" 可切（回溯到短切分）；最长优先语义不变
        assert_eq!(segment("nge").unwrap(), vec!["ng", "e"]);
    }
}
