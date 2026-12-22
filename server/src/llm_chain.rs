//! 云端大模型兜底链：多平台顺序兜底，本地 LLM 收尾（2026-11-05 主人定案：
//! 防单平台故障，本地 4B 作最后退路）。
//!
//! 配置文件（默认 ~/.config/lingxi/cloud-llm.conf，LINGXI_VOICE_LLM_CHAIN
//! 覆盖；桌面快捷方式可直接打开编辑）按节定义平台，按文件顺序尝试：
//!
//! ```text
//! [MiMo]
//! 名称 = MiMo
//! 地址 = https://token-plan-cn.xiaomimimo.com/v1/chat/completions
//! 模型 = mimo-v2.6-flash
//! key  = sk-xxx
//! 超时 = 8000            （毫秒，可选；缺省用 LINGXI_VOICE_LLM_TIMEOUT_MS）
//! ```
//!
//! 规则（voice.rs 调用侧执行）：
//! - 文件存在且至少一个有效平台（地址非空）→ 整链取代环境变量端点；
//!   缺失/无法读取/无有效平台 → 回退单平台 env 端点（原行为）；
//! - 传输类失败（地址非法/连不上/超时/HTTP 错/响应非 JSON）换下一个平台；
//! - 每次调用前现读文件：改完 key 保存即生效，无需重启 server。

use std::path::Path;
use std::time::Duration;

/// 链上的一个平台。
#[derive(Debug, Clone, PartialEq)]
pub struct Platform {
    pub name: String,
    /// 完整端点地址（http(s)://host[:port][/path]，路径即完整请求路径）
    pub url: String,
    /// 模型名（云端 API 必填；本地 llama-server 留空 = 请求体不带 model）
    pub model: String,
    pub api_key: String,
    /// 单平台超时；None = 调用方默认（voice 的 LINGXI_VOICE_LLM_TIMEOUT_MS）
    pub timeout: Option<Duration>,
    /// A7（FEATURES §4）: 平台专属请求体注入（单行 JSON 对象），浅并入请求体
    /// 同键覆盖——DeepSeek/MiMo 关思考 `{"thinking":{"type":"disabled"}}` 走这里
    /// （Qwen 系 chat_template_kwargs 对它们无效，主人 11-05 真链实测）。
    /// 缺失/解析失败 = 不注入（宽容）。
    pub extra: Option<serde_json::Map<String, serde_json::Value>>,
}

/// 解析兜底链配置文件。文件缺失/无法读取/无有效平台 → None（调用方回退
/// 环境变量端点）。宽容解析：注释（# 或 ; 行首）、未知字段、多余空白忽略；
/// 值可带一层引号。
pub fn load_file(path: &Path) -> Option<Vec<Platform>> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut out: Vec<Platform> = Vec::new();
    let mut cur: Option<Platform> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            // 新节：收上一节（地址为空的节丢弃），开新节
            if let Some(p) = cur.take() {
                push_valid(&mut out, p);
            }
            cur = Some(Platform {
                name: inner.trim().to_string(),
                url: String::new(),
                model: String::new(),
                api_key: String::new(),
                timeout: None,
                extra: None,
            });
            continue;
        }
        let Some(p) = cur.as_mut() else { continue }; // 节外散行忽略
        let Some((k, v)) = split_kv(line) else { continue };
        match k.as_str() {
            "名称" | "名字" | "name" => p.name = v,
            "地址" | "url" | "endpoint" => p.url = v,
            "模型" | "model" => p.model = v,
            "key" | "api_key" | "apikey" => p.api_key = v,
            "超时" | "timeout" | "timeout_ms" => {
                p.timeout = v.parse::<u64>().ok().map(Duration::from_millis)
            }
            "extra" => p.extra = serde_json::from_str(&v).ok(),
            _ => {} // 未知字段忽略
        }
    }
    if let Some(p) = cur.take() {
        push_valid(&mut out, p);
    }
    (!out.is_empty()).then_some(out)
}

/// 地址为空的节丢弃（用户写了节头还没填地址）。
fn push_valid(out: &mut Vec<Platform>, p: Platform) {
    if p.url.trim().is_empty() {
        return;
    }
    out.push(p);
}

/// A7: 平台 extra 浅并入请求体（同键覆盖）。extra 缺失/请求体非对象时原样返回。
pub fn merge_extra(body: &mut serde_json::Value, p: &Platform) {
    if let (Some(obj), Some(extra)) = (body.as_object_mut(), p.extra.as_ref()) {
        for (k, v) in extra {
            obj.insert(k.clone(), v.clone());
        }
    }
}

/// 按 = 拆键值，两侧去空白、值去一层成对引号。
fn split_kv(line: &str) -> Option<(String, String)> {
    let (k, v) = line.split_once('=')?;
    let k = k.trim().to_lowercase();
    let mut v = v.trim().to_string();
    if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"'))
            || (v.starts_with('\'') && v.ends_with('\'')))
    {
        v = v[1..v.len() - 1].to_string();
    }
    (!k.is_empty()).then_some((k, v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn write_tmp(name: &str, content: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "lingxi-chain-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::write(&p, content).unwrap();
        p
    }

    #[test]
    fn parses_two_platforms_in_order() {
        let p = write_tmp(
            "two",
            "# 注释行\n[MiMo]\n名称 = MiMo\n地址 = https://a.example/v1/chat/completions\n\
             模型 = mimo-v2.6-flash\nkey = sk-a\n超时 = 8000\n\n\
             [DeepSeek]\nname = DeepSeek\nurl = https://b.example/chat/completions\n\
             model = deepseek-flash\napi_key = sk-b\n",
        );
        let list = load_file(&p).unwrap();
        assert_eq!(list.len(), 2, "两节都要收进来");
        assert_eq!(list[0].name, "MiMo");
        assert_eq!(list[0].url, "https://a.example/v1/chat/completions");
        assert_eq!(list[0].model, "mimo-v2.6-flash");
        assert_eq!(list[0].api_key, "sk-a");
        assert_eq!(list[0].timeout, Some(Duration::from_millis(8000)));
        // 英文字段名同效
        assert_eq!(list[1].name, "DeepSeek");
        assert_eq!(list[1].api_key, "sk-b");
        assert_eq!(list[1].timeout, None);
    }

    #[test]
    fn missing_file_is_none() {
        assert!(load_file(Path::new("/tmp/lingxi-chain-definitely-missing.conf")).is_none());
    }

    #[test]
    fn no_valid_entry_is_none() {
        let p = write_tmp("empty", "[空节]\n名称 = 还没填地址\n\n[另一节]\n# 只有注释\n");
        assert!(load_file(&p).is_none(), "无有效平台应回退 env 端点");
    }

    #[test]
    fn tolerates_quotes_unknown_fields_and_blank_url_section() {
        let p = write_tmp(
            "loose",
            "[A]\nurl = \"https://a.example/x\"\n未知字段 = 忽略\nkey = 'sk-a'\n\n\
             [B]\n名称 = 空地址节\n\n[C]\nurl = https://c.example\n",
        );
        let list = load_file(&p).unwrap();
        assert_eq!(list.len(), 2, "空地址节 B 应丢弃");
        assert_eq!(list[0].url, "https://a.example/x");
        assert_eq!(list[0].api_key, "sk-a", "引号应剥掉");
        assert_eq!(list[1].name, "C");
    }

    #[test]
    fn timeout_junk_is_ignored() {
        let p = write_tmp("junk-timeout", "[A]\nurl = https://a.example\n超时 = abc\n");
        let list = load_file(&p).unwrap();
        assert_eq!(list[0].timeout, None, "非法超时应视作未设置");
    }

    #[test]
    fn extra_parses_and_merges_with_override() {
        let p = write_tmp(
            "extra",
            "[DS]\nurl = https://api.deepseek.com\nmodel = deepseek-flash\nkey = sk-a\n\
             extra = {\"thinking\":{\"type\":\"disabled\"}}\n",
        );
        let list = load_file(&p).unwrap();
        let extra = list[0].extra.as_ref().expect("extra 应解析成对象");
        assert_eq!(extra["thinking"]["type"], "disabled");
        let mut body = serde_json::json!({"model": "x", "thinking": {"type": "enabled"}});
        merge_extra(&mut body, &list[0]);
        assert_eq!(body["thinking"]["type"], "disabled", "同键覆盖");
        assert_eq!(body["model"], "x", "不同键保留");
        // 坏 JSON 宽容：extra 视作未设置
        let p2 = write_tmp("bad-extra", "[A]\nurl = https://a\nextra = not-json\n");
        assert!(load_file(&p2).unwrap()[0].extra.is_none(), "坏 extra 宽容忽略");
    }
}
