//! 云端 TLS 传输：委托系统 curl 子进程（2026-11-05 吸收 win 侧"端点即配置"
//! 机制时的补缺口实现）。
//!
//! 手写 HTTP 客户端（http.rs）保持"本机 llama-server 明文 POST"一件事不动
//! （零新依赖红线）；https 与带鉴权头的请求全部走本模块。TLS/系统证书/HTTP
//! 代理环境变量都交给 curl 处理（主流发行版自带，实测 8.18）。失败一律 Err，
//! 由调用方按 Transport 分类（重试/熔断/降级），与 http.rs 语义一致。

use crate::http::{Endpoint, Scheme};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

/// POST JSON 到 {scheme}://{host}:{port}{path}（api_key 非空时附
/// Authorization: Bearer 头，本地 llama-server --api-key 与云端 API 同一条
/// 路径）。key 经 argv 传入，同用户 ps 可见——单用户桌面与
/// /proc/<pid>/environ 同级，可接受。请求体量级 KB~十几 KB（prompt +
/// few-shot），小于管道缓冲（64KB），先写完再读不会死锁；响应体大小无上限
/// （与手写客户端口径一致）。
pub fn post_json_via_curl(
    ep: &Endpoint,
    path: &str,
    body: &str,
    api_key: Option<&str>,
    timeout: Duration,
) -> Result<String, String> {
    let scheme_str = match ep.scheme {
        Scheme::Http => "http",
        Scheme::Https => "https",
    };
    let url = format!("{scheme_str}://{}:{}{path}", ep.host, ep.port);
    // --max-time 支持小数（curl ≥7.36），整轮总预算语义与手写客户端一致
    let secs = format!("{}", timeout.as_secs_f64());
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",    // 静默但保留 stderr 错误行（诊断进 server 日志）
        "--fail", // HTTP >= 400 → 退出码 22（与手写客户端"非 2xx 即 Err"一致）
        "--max-time", &secs,
        "-X", "POST",
        "-H", "Content-Type: application/json",
        "-H", "Accept: application/json",
        "--data-binary", "@-", // body 走 stdin，不经 argv（长度/转义无忧）
        &url,
    ]);
    if let Some(key) = api_key {
        cmd.args(["-H", &format!("Authorization: Bearer {key}")]);
    }
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("curl 启动失败: {e}"))?;
    {
        let mut stdin = child.stdin.take().ok_or("curl stdin 不可用")?;
        stdin
            .write_all(body.as_bytes())
            .map_err(|e| format!("curl 写请求失败: {e}"))?;
    } // drop stdin → EOF，curl 收响应；curl 提前退出（超时/拒连）时 write 返回
      // EPIPE 即 Err，与手写客户端"瞬态失败"同语义
    let out = child
        .wait_with_output()
        .map_err(|e| format!("curl 等待失败: {e}"))?;
    if !out.status.success() {
        let code = out.status.code().unwrap_or(-1);
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("curl 退出码 {code}: {}", err.trim()));
    }
    String::from_utf8(out.stdout).map_err(|_| "响应体非 UTF-8".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;
    use std::thread;

    fn curl_available() -> bool {
        Command::new("curl").arg("--version").output().is_ok()
    }

    /// 读到 头+体 齐全（复用 http.rs 的口径），返回原始请求文本。
    fn read_request(s: &mut std::net::TcpStream) -> String {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 1024];
        loop {
            let n = s.read(&mut tmp).unwrap();
            buf.extend_from_slice(&tmp[..n]);
            let has_head = buf.windows(4).any(|w| w == b"\r\n\r\n");
            if has_head {
                let split = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
                let headers = String::from_utf8_lossy(&buf[..split]).to_lowercase();
                if let Some(cl) = headers
                    .lines()
                    .find(|l| l.starts_with("content-length:"))
                    .and_then(|l| l.split(':').nth(1))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                {
                    if buf.len() >= split + 4 + cl {
                        break;
                    }
                }
            }
        }
        String::from_utf8_lossy(&buf).into_owned()
    }

    fn respond(s: &mut std::net::TcpStream, status: &str, body: &str) {
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        s.write_all(resp.as_bytes()).unwrap();
    }

    #[test]
    fn curl_roundtrip_with_auth() {
        if !curl_available() {
            eprintln!("跳过: 系统无 curl");
            return;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let req = read_request(&mut s);
            respond(&mut s, "200 OK", r#"{"choices":[{"message":{"content":"今天"}}]}"#);
            req
        });
        let ep = Endpoint {
            scheme: Scheme::Http,
            host: "127.0.0.1".into(),
            port,
            path: None,
        };
        let got = post_json_via_curl(
            &ep,
            "/v1/chat/completions",
            "{\"a\":1}",
            Some("cloud-key-1"),
            Duration::from_secs(5),
        );
        assert_eq!(got.unwrap(), r#"{"choices":[{"message":{"content":"今天"}}]}"#);
        let req = seen.join().unwrap();
        assert!(req.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("Authorization: Bearer cloud-key-1"), "{req}");
        assert!(req.contains("Content-Type: application/json"), "{req}");
        assert!(req.ends_with("{\"a\":1}"), "{req}");
    }

    #[test]
    fn curl_no_key_no_auth_header() {
        if !curl_available() {
            eprintln!("跳过: 系统无 curl");
            return;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let req = read_request(&mut s);
            respond(&mut s, "200 OK", r#"{"ok":true}"#);
            req
        });
        let ep = Endpoint { scheme: Scheme::Http, host: "127.0.0.1".into(), port, path: None };
        post_json_via_curl(&ep, "/v1/chat/completions", "{}", None, Duration::from_secs(5))
            .unwrap();
        assert!(
            !seen.join().unwrap().contains("authorization:"),
            "无 key 时不应有鉴权头"
        );
    }

    #[test]
    fn curl_http_500_is_err() {
        if !curl_available() {
            eprintln!("跳过: 系统无 curl");
            return;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            respond(&mut s, "500 Bad", r#"{"error":"x"}"#);
        });
        let ep = Endpoint { scheme: Scheme::Http, host: "127.0.0.1".into(), port, path: None };
        let err =
            post_json_via_curl(&ep, "/v1/chat/completions", "{}", None, Duration::from_secs(5))
                .unwrap_err();
        assert!(err.contains("退出码"), "应报 curl 退出码: {err}");
    }

    #[test]
    fn curl_timeout_is_err() {
        if !curl_available() {
            eprintln!("跳过: 系统无 curl");
            return;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut tmp = [0u8; 1024];
            let _ = s.read(&mut tmp); // 收到请求即搁置，不回响应
            thread::sleep(Duration::from_millis(800));
            drop(s);
        });
        let ep = Endpoint { scheme: Scheme::Http, host: "127.0.0.1".into(), port, path: None };
        let err =
            post_json_via_curl(&ep, "/v1/chat/completions", "{}", None, Duration::from_millis(250))
                .unwrap_err();
        // curl 28 = OPERATION_TIMEDOUT
        assert!(err.contains("28"), "超时应报 curl 退出码 28: {err}");
    }
}
