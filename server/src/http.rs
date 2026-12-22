//! 极简 HTTP/1.1 客户端（SPEC-M3 决策点 1：手写，零新依赖）。
//!
//! 场景收窄到"本机 llama-server 的 POST JSON"一件事：明文 http://host:port 基址、
//! 单次请求、Connection: close、按 Content-Length 收包。llama-server 实测响应带
//! Content-Length（见 M3-PROGRESS 实测记录），无长度时退化为读到连接关闭。
//! 复用 workspace 已有的 serde_json 解析响应体，传输层不引任何第三方库
//! （禁 reqwest 级依赖是规格红线）。
//!
//! 云端端点（吸收 win 侧"端点即配置"机制，2026-11-05）：https 基址与带
//! 鉴权头的请求走 https.rs（系统 curl 子进程，TLS/证书/代理交给系统），
//! 本模块手写传输层保持零依赖红线不动；post_json_auth 是统一分流入口。

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// 端点协议：本机/局域网明文 vs 云端 TLS。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Https,
}

/// 解析后的服务端点（http://host[:port] 手写明文；https://host[:port][/path]
/// 经 https.rs 走系统 curl）。
#[derive(Debug, Clone, PartialEq)]
pub struct Endpoint {
    pub scheme: Scheme,
    pub host: String,
    pub port: u16,
    /// URL 内显式给出的请求路径（非空且非 "/" 时保留）。None = 调用方用默认
    /// 路径（/v1/chat/completions）；显式路径作为**完整请求路径**覆盖默认值，
    /// 支持云服务商异形端点（如智谱 /api/paas/v4）。
    pub path: Option<String>,
}

/// 解析 "http(s)://host[:port][/path]" 形式基址。其他 scheme 视为配置错误
/// （降级路径接管，不报错给用户）。
pub fn parse_endpoint(url: &str) -> Result<Endpoint, String> {
    let rest = url.trim();
    let (scheme, rest) = if let Some(r) = rest.strip_prefix("http://") {
        (Scheme::Http, r)
    } else if let Some(r) = rest.strip_prefix("https://") {
        (Scheme::Https, r)
    } else {
        return Err(format!("仅支持 http:// 或 https:// 基址: {url}"));
    };
    // authority 段 + 可选路径段（"/" 结尾视为无路径）
    let (authority, path) = match rest.split_once('/') {
        Some((a, p)) if !a.is_empty() => {
            let path = if p.is_empty() { None } else { Some(format!("/{p}")) };
            (a, path)
        }
        Some(_) => return Err(format!("主机为空: {url}")),
        None => (rest, None),
    };
    if authority.is_empty() {
        return Err(format!("主机为空: {url}"));
    }
    let default_port = if scheme == Scheme::Https { 443 } else { 80 };
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => {
            let port: u16 = port.parse().map_err(|_| format!("端口非法: {url}"))?;
            Ok(Endpoint { scheme, host: host.to_string(), port, path })
        }
        // 无端口或 host 含冒号（非 host:port 形式，如裸 IPv6）不支持
        Some(_) => Err(format!("端点形式不支持: {url}")),
        None => Ok(Endpoint { scheme, host: authority.to_string(), port: default_port, path }),
    }
}

/// POST JSON 到 {base}{path}，返回响应体。
/// timeout 是整轮调用（连接+写+读）的总预算；超时/断连/格式错误均返回 Err。
pub fn post_json(
    ep: &Endpoint,
    path: &str,
    body: &str,
    timeout: Duration,
) -> Result<String, String> {
    post_bytes(ep, path, "application/json", body.as_bytes(), timeout)
}

/// 统一入口：按端点形态与鉴权分流（enhance/voice/bench 共用）。
/// - http 且无 key：手写 TcpStream（本机场景零开销不变）；
/// - https 或带 key：系统 curl 子进程（TLS/证书/代理交给系统，手写传输层
///   保持零依赖红线不动）。
/// api_key 非空即附 Authorization: Bearer 头（本地 llama-server --api-key
/// 与云端 API 同一条路径）。timeout 语义与 post_json 一致：整轮总预算。
/// ep.path 非 None 时覆盖 path 参数（云服务商异形端点路径）。
pub fn post_json_auth(
    ep: &Endpoint,
    path: &str,
    body: &str,
    api_key: Option<&str>,
    timeout: Duration,
) -> Result<String, String> {
    let path = ep.path.as_deref().unwrap_or(path);
    match (ep.scheme, api_key) {
        (Scheme::Http, None) => post_json(ep, path, body, timeout),
        _ => crate::https::post_json_via_curl(ep, path, body, api_key, timeout),
    }
}

/// POST 任意字节体到 {base}{path}（P4: whisper-server /inference 走
/// multipart/form-data）。语义同 post_json：整轮超时预算，非 2xx/断连/格式
/// 错误均为 Err。
pub fn post_bytes(
    ep: &Endpoint,
    path: &str,
    content_type: &str,
    body: &[u8],
    timeout: Duration,
) -> Result<String, String> {
    let deadline = Instant::now() + timeout;
    let addr = (ep.host.as_str(), ep.port)
        .to_socket_addrs()
        .map_err(|e| format!("地址解析失败 {ep:?}: {e}"))?
        .next()
        .ok_or_else(|| format!("地址解析为空 {ep:?}"))?;
    let mut stream = TcpStream::connect_timeout(&addr, budget(deadline))
        .map_err(|e| format!("连接失败 {ep:?}: {e}"))?;
    stream
        .set_read_timeout(Some(budget(deadline)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(budget(deadline)))
        .map_err(|e| e.to_string())?;

    let head = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Content-Type: {ctype}\r\n\
         Accept: application/json\r\n\
         Content-Length: {len}\r\n\
         Connection: close\r\n\r\n",
        host = ep.host,
        port = ep.port,
        ctype = content_type,
        len = body.len(),
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body))
        .map_err(|e| format!("写请求失败: {e}"))?;

    // 增量读到 头+体 齐全或连接关闭；读超时由 socket 兜底
    let mut resp: Vec<u8> = Vec::with_capacity(2048);
    let mut buf = [0u8; 4096];
    loop {
        if let Some(total) = expected_len(&resp) {
            if resp.len() >= total {
                break;
            }
        }
        match stream.read(&mut buf) {
            Ok(0) => break, // 对端关闭（无 Content-Length 的兜底路径）
            Ok(n) => resp.extend_from_slice(&buf[..n]),
            Err(e) => return Err(format!("读响应失败: {e}")),
        }
    }
    parse_http_response(&resp)
}

/// 剩余时间预算（至少 1ms）。
fn budget(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1))
}

/// 头部解析后应读取的总字节数（头+体）；头部未收全返回 None。
fn expected_len(resp: &[u8]) -> Option<usize> {
    let split = find_header_end(resp)?;
    let headers = std::str::from_utf8(&resp[..split]).ok()?;
    let mut content_len: Option<usize> = None;
    for line in headers.split("\r\n").skip(1) {
        let Some((k, v)) = line.split_once(':') else { continue };
        if k.eq_ignore_ascii_case("content-length") {
            content_len = v.trim().parse().ok();
        }
    }
    content_len.map(|n| split + 4 + n)
}

fn find_header_end(resp: &[u8]) -> Option<usize> {
    resp.windows(4).position(|w| w == b"\r\n\r\n")
}

/// 解析状态行 + 头 + 体。非 2xx、缺体、非 UTF-8 均为 Err（计失败，走降级）。
pub fn parse_http_response(resp: &[u8]) -> Result<String, String> {
    let split = find_header_end(resp).ok_or("响应无头部结束标记")?;
    let headers = std::str::from_utf8(&resp[..split]).map_err(|_| "响应头非 UTF-8")?;
    let status = headers
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or("响应状态行非法")?;
    if !(200..300).contains(&status) {
        return Err(format!("HTTP 状态 {status}"));
    }
    let body_start = split + 4;
    let body: &[u8] = if let Some(total) = expected_len(resp) {
        // Content-Length 路径：长度必须已收全
        if resp.len() < total {
            return Err("响应体不完整".into());
        }
        &resp[body_start..total]
    } else {
        &resp[body_start..]
    };
    String::from_utf8(body.to_vec()).map_err(|_| "响应体非 UTF-8".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn endpoint_parsing() {
        assert_eq!(
            parse_endpoint("http://127.0.0.1:8080").unwrap(),
            Endpoint { scheme: Scheme::Http, host: "127.0.0.1".into(), port: 8080, path: None }
        );
        assert_eq!(
            parse_endpoint("http://localhost").unwrap(),
            Endpoint { scheme: Scheme::Http, host: "localhost".into(), port: 80, path: None }
        );
        assert_eq!(
            parse_endpoint("http://127.0.0.1:8080/").unwrap(),
            Endpoint { scheme: Scheme::Http, host: "127.0.0.1".into(), port: 8080, path: None }
        );
        assert!(parse_endpoint("ftp://x").is_err(), "其他 scheme 应拒绝");
        assert!(parse_endpoint("http://").is_err());
        assert!(parse_endpoint("http://h:99999").is_err(), "端口越界应拒绝");
        assert!(parse_endpoint("http://:8080").is_err(), "空主机应拒绝");
    }

    #[test]
    fn endpoint_parsing_cloud() {
        // 云端形态（2026-11-05 吸收）：https 接受、默认 443、显式路径全保留
        assert_eq!(
            parse_endpoint("https://api.example.com").unwrap(),
            Endpoint { scheme: Scheme::Https, host: "api.example.com".into(), port: 443, path: None }
        );
        assert_eq!(
            parse_endpoint("https://api.example.com:8443/v1/chat/completions").unwrap(),
            Endpoint {
                scheme: Scheme::Https,
                host: "api.example.com".into(),
                port: 8443,
                path: Some("/v1/chat/completions".into())
            }
        );
        // 云服务商异形路径作为完整请求路径（post_json_auth 里覆盖默认值）
        assert_eq!(
            parse_endpoint("https://open.bigmodel.cn/api/paas/v4").unwrap(),
            Endpoint {
                scheme: Scheme::Https,
                host: "open.bigmodel.cn".into(),
                port: 443,
                path: Some("/api/paas/v4".into())
            }
        );
        assert_eq!(
            parse_endpoint("http://192.0.2.26:8081/v1/chat/completions").unwrap(),
            Endpoint {
                scheme: Scheme::Http,
                host: "192.0.2.26".into(),
                port: 8081,
                path: Some("/v1/chat/completions".into())
            }
        );
        assert!(parse_endpoint("https://").is_err(), "https 空主机应拒绝");
        assert!(parse_endpoint("https://h:99999").is_err(), "https 端口越界应拒绝");
    }

    #[test]
    fn parse_response_variants() {
        let ok = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
        assert_eq!(parse_http_response(ok).unwrap(), "hello");
        let eof = b"HTTP/1.0 200 OK\r\n\r\nworld";
        assert_eq!(parse_http_response(eof).unwrap(), "world");
        assert!(parse_http_response(b"HTTP/1.1 500 X\r\nContent-Length: 0\r\n\r\n").is_err());
        assert!(parse_http_response(b"garbage").is_err());
        let short = b"HTTP/1.1 200 OK\r\nContent-Length: 99\r\n\r\nab";
        assert!(parse_http_response(short).is_err(), "体不完整应拒绝");
    }

    /// 端到端: 假 HTTP 服务收到的请求行/头正确，响应回传内容。
    #[test]
    fn post_json_roundtrip() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let ep = parse_endpoint(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let seen = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            // 读到头部结束 + Content-Length 体
            loop {
                let n = s.read(&mut tmp).unwrap();
                buf.extend_from_slice(&tmp[..n]);
                if find_header_end(&buf).is_some() {
                    if let Some(total) = expected_len(&buf) {
                        if buf.len() >= total {
                            break;
                        }
                    }
                }
            }
            let text = String::from_utf8_lossy(&buf).into_owned();
            let body = r#"{"choices":[{"message":{"content":"今天"}}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            s.write_all(resp.as_bytes()).unwrap();
            text
        });
        let got = post_json(&ep, "/v1/chat/completions", "{\"a\":1}", Duration::from_secs(2));
        assert_eq!(got.unwrap(), r#"{"choices":[{"message":{"content":"今天"}}]}"#);
        let req = seen.join().unwrap();
        assert!(req.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("Content-Length: 7"), "{req}");
        assert!(req.contains("Connection: close"), "{req}");
        assert!(req.ends_with("{\"a\":1}"), "{req}");
    }

    /// 统一入口分流：http + key 同样走 curl 传输（鉴权头一条路径），
    /// 请求必须带 Authorization 头；无 key 仍走手写客户端（roundtrip 已覆盖）。
    #[test]
    fn post_json_auth_http_key_via_curl() {
        if std::process::Command::new("curl").arg("--version").output().is_err() {
            eprintln!("跳过: 系统无 curl");
            return;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let ep = parse_endpoint(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let seen = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            loop {
                let n = s.read(&mut tmp).unwrap();
                buf.extend_from_slice(&tmp[..n]);
                if find_header_end(&buf).is_some() {
                    if let Some(total) = expected_len(&buf) {
                        if buf.len() >= total {
                            break;
                        }
                    }
                }
            }
            let body = r#"{"choices":[{"message":{"content":"今天"}}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            s.write_all(resp.as_bytes()).unwrap();
            String::from_utf8_lossy(&buf).into_owned()
        });
        let got = post_json_auth(
            &ep,
            "/v1/chat/completions",
            "{\"a\":1}",
            Some("test-key-123"),
            Duration::from_secs(5),
        );
        assert_eq!(got.unwrap(), r#"{"choices":[{"message":{"content":"今天"}}]}"#);
        let req = seen.join().unwrap();
        assert!(req.contains("POST /v1/chat/completions HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("Authorization: Bearer test-key-123"), "{req}");
        assert!(req.contains("Content-Type: application/json"), "{req}");
        assert!(req.ends_with("{\"a\":1}"), "{req}");
    }
}
