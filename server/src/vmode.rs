//! A21 V 模式（2026-12-06）：数字/日期/时间/星期的快速输入。
//!
//! 触发=组合串以 `v` 开头（拼音音节表无 v 声母，永不与正常打字冲突——
//! v 只作 ü 出现在 lv/nv 音节内部）。纯本地规则零模型，server 侧独立 op
//! （vmode_query），不走 engine beam。
//!
//! 形态（候选列表首位=空格默认上屏项）：
//!   v1984    → 一千九百八十四 / 壹仟玖佰捌拾肆 / 壹仟玖佰捌拾肆元整
//!   v3+4*2   → 11 / 十一（先乘除后加减、支持括号；除零/非法=空候选）
//!   vrq      → 今天各种日期格式（rq=「日期」拼音首字母）
//!   vsj      → 当前时间（sj=时间）
//!   vxq      → 星期几（xq=星期）
//!   v3.14    → 三点一四（小数逐位读）
//!
//! 中文数字转换覆盖经典零头坑（1024→一千零二十四、10000→一万、
//! 100000001→一亿零一）；大写=人民币规范（壹贰叁…拾佰仟万亿）。

use std::time::{SystemTime, UNIX_EPOCH};

/// 入口：buffer 原文（含前导 v；大写 V 同入口——buffer 恒小写，防御性
/// 支持）。返回候选列表（可空——空=非法 V 串，前端原样上屏兜底）。
pub fn resolve(input: &str) -> Vec<String> {
    let lower_input = input.to_lowercase();
    let Some(body) = lower_input.strip_prefix('v') else {
        return vec![];
    };
    if body.is_empty() || body.len() > 32 {
        return vec![];
    }
    let lower = body.to_lowercase();
    match lower.as_str() {
        "rq" => return date_candidates(),
        "sj" => return time_candidates(),
        "xq" => return weekday_candidates(),
        _ => {}
    }
    if lower.bytes().all(|b| b.is_ascii_digit()) && !lower.is_empty() {
        return number_candidates(&lower);
    }
    // 小数（v3.14 → 三点一四）：含点且其余全数字
    if lower.contains('.') && lower.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        if let Ok(v) = lower.parse::<f64>() {
            return vec![float_to_cn(v)];
        }
        return vec![];
    }
    // 算式：含运算符且除运算符/数字/括号/点外无其他字符
    let is_calc = lower.bytes().any(|b| matches!(b, b'+' | b'-' | b'*' | b'/'))
        && lower
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'*' | b'/' | b'(' | b')' | b'.'));
    if is_calc {
        return calc_candidates(&lower);
    }
    vec![]
}

// ===== 中文数字 =====

const CN_DIGITS: &[&str] = &["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
const CN_UNITS: &[&str] = &["", "十", "百", "千"];
const CN_BIG: &[&str] = &["", "万", "亿", "万亿", "亿亿"];
const CN_DIGITS_UP: &[&str] = &["零", "壹", "贰", "叁", "肆", "伍", "陆", "柒", "捌", "玖"];
const CN_UNITS_UP: &[&str] = &["", "拾", "佰", "仟"];

/// u64 → 中文小写数字（10_000 → 一万；1_000_000_001 → 十亿零一）。
pub fn num_to_cn(n: u64) -> String {
    num_to_cn_inner(n, CN_DIGITS, CN_UNITS)
}

/// u64 → 中文大写（人民币数字规范：1_000_000_001 → 拾亿零壹）。
pub fn num_to_cn_upper(n: u64) -> String {
    num_to_cn_inner(n, CN_DIGITS_UP, CN_UNITS_UP)
}

/// 分段算法：按万进制切节（个/万/亿…），每节内按千百十展开；
/// 节内中间零合并为一个「零」、节头零在上一节非零时补「零」、
/// 万/亿节全零且下节有值时不重复念（100000001 → 一亿零一）。
/// CN_BIG 覆盖 u64 全域（最高节 10^16=亿亿）——旧表到「万亿」为止，
/// si.min(len-1) 会把 ≥1e16 的节重复挂「万亿」（v12345678901234567
/// 出「…万亿万亿」，2026-12-09 复核 P2）。
fn num_to_cn_inner(n: u64, digits: &[&str], units: &[&str]) -> String {
    if n == 0 {
        return digits[0].to_string();
    }
    let mut sections: Vec<u64> = Vec::new(); // 低 → 高（每节 0..9999）
    let mut x = n;
    while x > 0 {
        sections.push(x % 10_000);
        x /= 10_000;
    }
    let mut out = String::new();
    let mut pending_zero = false;
    for si in (0..sections.len()).rev() {
        let sec = sections[si];
        let big = CN_BIG[si.min(CN_BIG.len() - 1)];
        if sec == 0 {
            // 全零节：仅当更高节已输出非零且更低节仍有值时，需要「零」占位
            // ——由下一轮（更低节）输出时处理（pending_zero 标记）。
            if !out.is_empty() {
                pending_zero = true;
            }
            continue;
        }
        if !out.is_empty() && pending_zero {
            out.push_str(digits[0]);
            pending_zero = false;
        } else if !out.is_empty() && sec < 1000 {
            // 节头缺位（如 一亿零…更高位已出、本节<1000）同样补零
            out.push_str(digits[0]);
        }
        if si > 0 && !big.is_empty() {
            // 万/亿节名跟在本节文字后
            let sec_str = section_to_cn(sec, digits, units);
            out.push_str(&sec_str);
            out.push_str(big);
        } else {
            let sec_str = section_to_cn(sec, digits, units);
            out.push_str(&sec_str);
        }
    }
    out
}

/// 0..9999 的节内展开（一千零二十四；十、二十一等习惯形）。
fn section_to_cn(sec: u64, digits: &[&str], units: &[&str]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut zero_pending = false;
    let mut nonzero_seen = false;
    for ui in (0..4).rev() {
        let d = (sec / 10u64.pow(ui)) % 10;
        if d == 0 {
            if nonzero_seen {
                zero_pending = true;
            }
            continue;
        }
        if zero_pending {
            parts.push(digits[0].to_string());
            zero_pending = false;
        }
        if !(ui == 1 && d == 1 && !nonzero_seen) {
            // 「十」习惯形：10-19 念「十」不念「一十」（大写口径同人民币习惯）
            parts.push(digits[d as usize].to_string());
        }
        parts.push(units[ui as usize].to_string());
        nonzero_seen = true;
    }
    if parts.is_empty() {
        return digits[0].to_string();
    }
    parts.join("")
}

/// 浮点 → 中文（整数部分转换 + 小数逐位「点X」）。负号原样带（算式中间值
/// 不出现负数——除法可能出小数不出负数；防御性支持）。
fn float_to_cn(v: f64) -> String {
    let neg = v < 0.0;
    let a = v.abs();
    let int_part = a.trunc() as u64;
    let mut s = String::new();
    if neg {
        s.push_str("负");
    }
    s.push_str(&num_to_cn(int_part));
    let frac = a - a.trunc();
    if frac > 1e-9 {
        s.push_str("点");
        // 小数逐位：×1e6 取整后补零到 6 位，按 10^-1 起逐位读（"500000"
        // → 五；"050000" → 零五），去掉更低位无效尾零。截尾不四舍五入。
        let scaled = ((frac * 1e6).round() as u64).min(999_999);
        let mut chars: Vec<char> = format!("{scaled:06}").chars().collect();
        while chars.len() > 1 && *chars.last().unwrap() == '0' {
            chars.pop();
        }
        for c in chars {
            s.push_str(CN_DIGITS[c.to_digit(10).unwrap_or(0) as usize]);
        }
    }
    s
}

// ===== 数字候选（v1984）=====

fn number_candidates(digits: &str) -> Vec<String> {
    let Ok(n) = digits.parse::<u64>() else {
        return vec![];
    };
    let mut out = vec![num_to_cn(n), num_to_cn_upper(n)];
    out.push(format!("{}元整", num_to_cn_upper(n)));
    out
}

// ===== 四则计算 =====

/// 递归下降求值：expr(+/-) → term(*)/(/) → factor(数字/括号)。
/// 除零/垃圾输入返回 None（空候选 → 前端原样上屏）。
fn eval_expr(s: &str) -> Option<f64> {
    let b: Vec<char> = s.chars().collect();
    let mut pos = 0usize;
    let v = expr(&b, &mut pos)?;
    // 全串消费（残余字符=非法）
    if pos != b.len() {
        return None;
    }
    if v.is_finite() {
        Some(v)
    } else {
        None
    }
}

fn expr(b: &[char], pos: &mut usize) -> Option<f64> {
    let mut v = term(b, pos)?;
    while *pos < b.len() && matches!(b[*pos], '+' | '-') {
        let op = b[*pos];
        *pos += 1;
        let r = term(b, pos)?;
        v = if op == '+' { v + r } else { v - r };
    }
    Some(v)
}

fn term(b: &[char], pos: &mut usize) -> Option<f64> {
    let mut v = factor(b, pos)?;
    while *pos < b.len() && matches!(b[*pos], '*' | '/') {
        let op = b[*pos];
        *pos += 1;
        let r = factor(b, pos)?;
        v = if op == '*' { v * r } else if r == 0.0 { return None; } else { v / r };
    }
    Some(v)
}

fn factor(b: &[char], pos: &mut usize) -> Option<f64> {
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == '(' {
        *pos += 1;
        let v = expr(b, pos)?;
        skip_ws(b, pos);
        if *pos < b.len() && b[*pos] == ')' {
            *pos += 1;
            return Some(v);
        }
        return None;
    }
    let start = *pos;
    while *pos < b.len() && (b[*pos].is_ascii_digit() || b[*pos] == '.') {
        *pos += 1;
    }
    if start == *pos {
        return None;
    }
    b[start..*pos].iter().collect::<String>().parse::<f64>().ok()
}

fn skip_ws(b: &[char], pos: &mut usize) {
    while *pos < b.len() && b[*pos].is_whitespace() {
        *pos += 1;
    }
}

fn fmt_num(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        // 浮点尾巴清理（0.30000000000000004 类）：6 位有效截尾
        format!("{:.6}", v)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

fn calc_candidates(expr: &str) -> Vec<String> {
    let Some(v) = eval_expr(expr) else {
        return vec![];
    };
    let int_ok = v == v.trunc() && v >= 0.0 && v < 1e16;
    let mut out = vec![fmt_num(v)];
    if int_ok {
        out.push(num_to_cn(v as u64));
    } else {
        out.push(float_to_cn(v));
    }
    out
}

// ===== 日期/时间/星期 =====

fn now_local_parts() -> (i64, u32, u32, u32, u32, u32) {
    // 服务器本地时间（个人单机场景，server 与主人同时区）。
    // 2026-12-09 修复：此前裸 epoch 除 86400 算的是 UTC——机器在 UTC+8，
    // 每天 0-8 点时间/日期/星期候选慢 8 小时。std 无本地时区 API，用
    // local_offset_secs 手工取偏移再加回（零依赖；chrono 在 win-gnu 目标
    // 链上因 dlltool/raw-dylib 编不过，弃）。
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + local_offset_secs();
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (y, m, d) = crate::learn::civil_from_days(days);
    (
        y,
        m,
        d,
        (sod / 3600) as u32,
        ((sod % 3600) / 60) as u32,
        (sod % 60) as u32,
    )
}

/// 本地时区相对 UTC 的偏移（秒，东八区=+28800）。std 无本地时区 API，
/// 零依赖手工取：Windows=GetTimeZoneInformation（DST 生效时含 DaylightBias），
/// Unix=localtime_r 的 tm_gmtoff（glibc/musl 的 tm 尾部同布局）。
fn local_offset_secs() -> i64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Systemtime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        impl Systemtime {
            const ZERO: Systemtime = Systemtime {
                year: 0,
                month: 0,
                day_of_week: 0,
                day: 0,
                hour: 0,
                minute: 0,
                second: 0,
                milliseconds: 0,
            };
        }
        #[repr(C)]
        struct Tzi {
            bias: i32,
            std_name: [u16; 32],
            std_date: Systemtime,
            std_bias: i32,
            dlt_name: [u16; 32],
            dlt_date: Systemtime,
            dlt_bias: i32,
        }
        extern "system" {
            fn GetTimeZoneInformation(lp: *mut Tzi) -> u32;
        }
        const TIME_ZONE_ID_DAYLIGHT: u32 = 2;
        let mut tzi = Tzi {
            bias: 0,
            std_name: [0; 32],
            std_date: Systemtime::ZERO,
            std_bias: 0,
            dlt_name: [0; 32],
            dlt_date: Systemtime::ZERO,
            dlt_bias: 0,
        };
        let id = unsafe { GetTimeZoneInformation(&mut tzi) };
        // UTC = 本地 + Bias（标准时）/ + Bias + DaylightBias（夏令时中）
        let mut offset_min = -(tzi.bias as i64);
        if id == TIME_ZONE_ID_DAYLIGHT {
            offset_min -= tzi.dlt_bias as i64;
        }
        offset_min * 60
    }
    #[cfg(unix)]
    {
        // glibc/musl 的 struct tm：9 个 POSIX 字段 + gmtoff(long) + zone(*char)
        #[repr(C)]
        struct Tm {
            sec: i32,
            min: i32,
            hour: i32,
            mday: i32,
            mon: i32,
            year: i32,
            wday: i32,
            yday: i32,
            isdst: i32,
            gmtoff: i64,
            zone: *const i8,
        }
        extern "C" {
            fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
        }
        let t = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let mut tm = Tm {
            sec: 0,
            min: 0,
            hour: 0,
            mday: 0,
            mon: 0,
            year: 0,
            wday: 0,
            yday: 0,
            isdst: 0,
            gmtoff: 0,
            zone: std::ptr::null(),
        };
        unsafe {
            if localtime_r(&t, &mut tm).is_null() {
                return 0;
            }
        }
        tm.gmtoff
    }
}

pub fn date_candidates() -> Vec<String> {
    let (y, m, d, _, _, _) = now_local_parts();
    // 中文日期规范读法：年份逐位（2026 → 二〇二六，年份习惯用「〇」不用
    // 「零」），月日按数值转换（十二月六日）。
    const YEAR_DIGITS: &[&str] = &["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    let cn_year: String = y
        .to_string()
        .chars()
        .map(|c| YEAR_DIGITS[c.to_digit(10).unwrap_or(0) as usize])
        .collect();
    vec![
        format!("{y}年{m}月{d}日"),
        format!("{y}-{m:02}-{d:02}"),
        format!("{y}/{m:02}/{d:02}"),
        format!("{m}月{d}日"),
        format!("{m:02}-{d:02}"),
        format!("{cn_year}年{}月{}日", num_to_cn(m as u64), num_to_cn(d as u64)),
    ]
}

pub fn time_candidates() -> Vec<String> {
    let (_, _, _, h, mi, s) = now_local_parts();
    vec![
        format!("{h:02}:{mi:02}"),
        format!("{h:02}时{mi:02}分"),
        format!("{h:02}:{mi:02}:{s:02}"),
        format!("{h:02}点{mi:02}分"),
    ]
}

/// days → 星期几（0=日 … 6=六；1970-01-01=周四）。
fn weekday_of(days: i64) -> u32 {
    ((days + 4).rem_euclid(7)) as u32
}

pub fn weekday_candidates() -> Vec<String> {
    // 本地日（epoch + 时区偏移）定星期
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + local_offset_secs();
    let days = secs.div_euclid(86_400);
    const NAMES: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];
    let w = weekday_of(days) as usize;
    vec![format!("星期{}", NAMES[w]), format!("周{}", NAMES[w]), format!("礼拜{}", NAMES[w])]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 本地时区偏移在真实时区域间内（±14h；两台机器都是 UTC+8）。
    #[test]
    fn local_offset_is_sane() {
        let o = local_offset_secs();
        assert!(((-14 * 3600)..=(14 * 3600)).contains(&o), "offset = {o}");
    }

    /// 中文数字经典零头坑全覆盖（节内零/节间零/习惯「十」/大节全零）。
    #[test]
    fn num_to_cn_classic_pitfalls() {
        assert_eq!(num_to_cn(0), "零");
        assert_eq!(num_to_cn(10), "十");
        assert_eq!(num_to_cn(11), "十一");
        assert_eq!(num_to_cn(21), "二十一");
        assert_eq!(num_to_cn(100), "一百");
        // 亿亿节（≥1e16，2026-12-09 复核：旧表 si.min(len-1) 重复挂「万亿」）
        assert_eq!(num_to_cn(10_000_000_000_000_000), "一亿亿");
        assert_eq!(num_to_cn(10_000_000_000_000_001), "一亿亿零一");
        assert_eq!(num_to_cn(18_000_000_000_000_000), "一亿亿八千万亿");
        assert_eq!(
            num_to_cn(u64::MAX),
            "一千八百四十四亿亿六千七百四十四万亿零七百三十七亿零九百五十五万一千六百一十五"
        );
        assert_eq!(num_to_cn(102), "一百零二");
        assert_eq!(num_to_cn(1024), "一千零二十四");
        assert_eq!(num_to_cn(1005), "一千零五");
        assert_eq!(num_to_cn(10500), "一万零五百");
        assert_eq!(num_to_cn(10000), "一万");
        assert_eq!(num_to_cn(100000), "十万");
        assert_eq!(num_to_cn(1_0000_0000), "一亿");
        assert_eq!(num_to_cn(1_0000_0001), "一亿零一");
        assert_eq!(num_to_cn(1_0000_1001), "一亿零一千零一");
        assert_eq!(num_to_cn(1234_5678), "一千二百三十四万五千六百七十八");
        // 大写
        assert_eq!(num_to_cn_upper(1024), "壹仟零贰拾肆");
        assert_eq!(num_to_cn_upper(10000), "壹万");
        assert_eq!(num_to_cn_upper(10), "拾");
        assert_eq!(num_to_cn_upper(110), "壹佰壹拾");
    }

    /// 四则：优先级/括号/除零/浮点清理。
    #[test]
    fn calc_priority_and_edge() {
        assert_eq!(calc_candidates("3+4*2")[0], "11");
        assert_eq!(calc_candidates("3+4*2")[1], "十一");
        assert_eq!(calc_candidates("(1+2)*3")[0], "9");
        assert_eq!(calc_candidates("10/4")[0], "2.5");
        assert_eq!(calc_candidates("10/4")[1], "二点五");
        assert_eq!(calc_candidates("1/0"), Vec::<String>::new(), "除零=空候选");
        assert_eq!(calc_candidates("3+"), Vec::<String>::new(), "残缺算式=空");
        assert_eq!(calc_candidates("0.1+0.2")[0], "0.3", "浮点尾巴清理");
        assert_eq!(resolve("v100/4*2+1")[0], "51");
    }

    /// 时间系候选形状 + 入口判定（v 词头、大小写、非法串）。
    #[test]
    fn time_family_and_entry() {
        let d = resolve("vrq");
        assert!(d.iter().any(|s| s.contains("年") && s.contains("月") && s.contains("日")));
        assert!(d.iter().any(|s| s.contains('-')));
        let t = resolve("vsj");
        assert!(t.iter().any(|s| s.contains(':')));
        let w = resolve("vxq");
        assert!(w.iter().any(|s| s.starts_with("星期")));
        assert!(resolve("v1984").contains(&"一千九百八十四".to_string()));
        assert!(resolve("V1984").contains(&"一千九百八十四".to_string()), "大写 V 同入口");
        assert!(resolve("vxyz").is_empty(), "非法 V 串=空（前端原样上屏）");
        assert!(resolve("v").is_empty());
        assert!(resolve("1984").is_empty(), "无 v 词头不进模式");
    }
}
