//! 集成测试：启动真实 lingxi-server 二进制，走完整 IPC/JSON 链路
//! （unix = Unix socket，windows = 命名管道，见 lingxi_server::ipc）。
//! 词库目录缺失时跳过。

use lingxi_server::ipc;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

struct Server {
    child: Child,
    sock: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // unix socket 文件清理；windows 命名管道随进程消失
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.sock);
    }
}

/// 唯一端点：unix = 临时目录 socket 文件；windows = 一次性命名管道。
fn endpoint() -> PathBuf {
    let name = format!(
        "lingxi-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    #[cfg(unix)]
    {
        std::env::temp_dir().join(format!("{name}.sock"))
    }
    #[cfg(windows)]
    {
        PathBuf::from(format!(r"\\.\pipe\{name}"))
    }
}

fn spawn_server() -> Option<Server> {
    let dict_dir = lingxi_core::config::dict_dir();
    if !dict_dir.join("8105.dict.yaml").exists() {
        eprintln!("跳过: 词库目录不存在");
        return None;
    }
    let sock = endpoint();
    // ROADMAP §3.1/§3.2 测试隔离: 集成测试拉起的 server 全部状态文件走 /tmp
    // ——否则每次 cargo test 都写真实 learned/commits（实测曾触发真实数据
    // 迁移与打点污染）。
    let iso = std::env::temp_dir().join(format!(
        "lingxi-ipc-iso-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&iso).unwrap();
    let iso_learned = iso.join("learned.dict.yaml");
    let iso_log = iso.join("commits.log");
    let child = Command::new(env!("CARGO_BIN_EXE_lingxi-server"))
        .arg("--socket")
        .arg(&sock)
        .env("LINGXI_LEARNED_PATH", &iso_learned)
        .env("LINGXI_LOG_PATH", &iso_log)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("无法启动 lingxi-server");
    // 等待端点就绪（ping 应答即完全就绪）
    for _ in 0..200 {
        if ipc::endpoint_alive(&sock) {
            return Some(Server { child, sock });
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    panic!("server socket 未能就绪");
}

fn roundtrip(sock: &PathBuf, req: &str) -> String {
    let mut s = ipc::Stream::connect(sock).expect("连接失败");
    writeln!(s, "{req}").unwrap();
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).unwrap();
    line.trim_end().to_string()
}

#[test]
fn ipc_full_flow() {
    let Some(server) = spawn_server() else { return };

    // ping
    assert_eq!(roundtrip(&server.sock, r#"{"op":"ping"}"#), r#"{"ok":true}"#);

    // query: M1 关键用例
    let r = roundtrip(&server.sock, r#"{"op":"query","input":"shijian","limit":5}"#);
    let v: serde_json::Value = serde_json::from_str(&r).unwrap();
    assert_eq!(v["ok"], true, "{r}");
    assert_eq!(v["candidates"][0]["text"], "时间");

    let r = roundtrip(&server.sock, r#"{"op":"query","input":"zhongg","limit":5}"#);
    let v: serde_json::Value = serde_json::from_str(&r).unwrap();
    assert_eq!(v["candidates"][0]["text"], "中", "partial 输入第一位应为完整部分单字");

    // commit 应答 + 重复请求（连接复用）
    assert_eq!(roundtrip(&server.sock, r#"{"op":"commit","text":"时间"}"#), r#"{"ok":true}"#);
    let r = roundtrip(&server.sock, r#"{"op":"ping"}"#);
    assert_eq!(r, r#"{"ok":true}"#);

    // 非法请求返回错误形态
    let r = roundtrip(&server.sock, "garbage");
    assert!(r.contains(r#""ok":false"#), "{r}");
}
