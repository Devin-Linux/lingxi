//! IPC 端点门面：unix = Unix domain socket，windows = 命名管道（行 JSON 协议不变）。
//!
//! 两侧对齐的语义（W1 移植，docs/WINDOWS.md §6）：
//! - [`Listener::bind`] + `incoming()` 迭代阻塞等待新连接（同 unix accept）；
//! - [`Stream`]: `Read`/`Write`、`set_read_timeout`、`connect`（端点不存在即失败）；
//! - EOF 语义：对端断开后读返回 0（`BufReader::read_line` 得到空行）；
//! - 读超时：unix 由 SO_RCVTIMEO 承担，windows 用 overlapped I/O +
//!   `WaitForSingleObject` + `CancelIoEx` 实现（endpoint_alive 300ms、learn_ipc 3s）。
//!
//! Windows 实现零 crate 依赖：kernel32 直接 FFI（沿用仓库"仅 serde 依赖"的约定）。
//! 管道为字节模式（PIPE_TYPE_BYTE），`BufRead` 语义与 socket 完全一致。
//! 管道名统一 `\\.\pipe\` 前缀；`--socket` 参数带不带前缀都收（[`canonical`]）。
//!
//! 注意：协议层（protocol.rs 行分隔 JSON）与本项目无平台耦合；本文档只替换
//! 传输层。命名管道对象随进程消失，因此 windows 侧没有"残留 socket 文件"
//! 概念，bind 前的清理（[`pre_bind`]）为空操作。

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

// ===== 平台默认端点路径 =====

#[cfg(unix)]
pub fn default_path() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/user").join(format!("{}", uid())))
        .join("lingxi.sock")
}

/// 避免 libc 依赖：uid 经 $UID 兜底。
#[cfg(unix)]
fn uid() -> u32 {
    std::env::var("UID").ok().and_then(|s| s.parse().ok()).unwrap_or(1000)
}

#[cfg(windows)]
pub fn default_path() -> PathBuf {
    PathBuf::from(r"\\.\pipe\lingxi")
}

/// 归一化 `--socket` 参数：windows 上把裸名字补上 `\\.\pipe\` 前缀
/// （`lingxi-test` → `\\.\pipe\lingxi-test`）；带前缀或 unix 路径原样返回。
#[cfg(windows)]
pub fn canonical(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if s.starts_with(r"\\.\pipe\") {
        path.to_path_buf()
    } else {
        PathBuf::from(format!(r"\\.\pipe\{}", s.trim_start_matches('\\')))
    }
}

#[cfg(unix)]
pub fn canonical(path: &Path) -> PathBuf {
    path.to_path_buf()
}

// ===== bind 前清理 =====

/// bind 前的端点清理：unix 删除上次崩溃残留的 socket 文件（调用前应已用
/// [`endpoint_alive`] 确认没有活着的 server）；windows 命名管道随进程消失，
/// 无残留文件，空操作。
#[cfg(unix)]
pub fn pre_bind(path: &Path) {
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(windows)]
pub fn pre_bind(_path: &Path) {}

// ===== 存活探测（两侧共用，读超时 300ms）=====

/// 端点已存在时探测：活着的 server（ping 应答）返回 true。
pub fn endpoint_alive(path: &Path) -> bool {
    let Ok(mut s) = Stream::connect(path) else {
        return false;
    };
    s.set_read_timeout(Some(Duration::from_millis(300))).ok();
    if writeln!(s, r#"{{"op":"ping"}}"#).is_err() {
        return false;
    }
    let mut line = String::new();
    BufReader::new(&mut s).read_line(&mut line).is_ok()
        && line.contains(r#""ok":true"#)
}

// ===== unix 实现：std Unix socket 的 newtype 包装（与 windows 侧对称）=====
// 不能直接 `impl UnixStream`：类型别名指向 std 类型，固有 impl 违反孤儿规则
// （E0116/E0117，Linux 交叉检查实测）。

#[cfg(unix)]
pub struct Listener(std::os::unix::net::UnixListener);

#[cfg(unix)]
pub struct Incoming<'a> {
    inner: std::os::unix::net::Incoming<'a>,
}

#[cfg(unix)]
impl Listener {
    pub fn bind(path: &Path) -> std::io::Result<Listener> {
        Ok(Listener(std::os::unix::net::UnixListener::bind(path)?))
    }

    pub fn incoming(&self) -> Incoming<'_> {
        Incoming { inner: self.0.incoming() }
    }
}

#[cfg(unix)]
impl Iterator for Incoming<'_> {
    type Item = std::io::Result<Stream>;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|r| r.map(Stream))
    }
}

#[cfg(unix)]
pub struct Stream(std::os::unix::net::UnixStream);

#[cfg(unix)]
impl Stream {
    pub fn connect(path: &Path) -> std::io::Result<Stream> {
        Ok(Stream(std::os::unix::net::UnixStream::connect(path)?))
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()> {
        self.0.set_read_timeout(timeout)
    }

    /// 连接对端标识（日志用）。
    pub fn peer_label(&self) -> String {
        self.0
            .peer_addr()
            .map(|a| format!("{a:?}"))
            .unwrap_or_else(|_| "unknown".to_string())
    }
}

#[cfg(unix)]
impl std::io::Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        std::io::Read::read(&mut self.0, buf)
    }
}

#[cfg(unix)]
impl std::io::Write for Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        std::io::Write::write(&mut self.0, buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        std::io::Write::flush(&mut self.0)
    }
}

// ===== windows 实现：命名管道 + kernel32 FFI（零 crate 依赖）=====

#[cfg(windows)]
mod pipe {
    #![allow(non_snake_case, non_camel_case_types)]
    use std::ffi::c_void;

    pub type HANDLE = *mut c_void;
    pub type DWORD = u32;
    pub type BOOL = i32;
    pub type LPCWSTR = *const u16;

    pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
    pub const INFINITE: DWORD = 0xFFFF_FFFF;
    pub const WAIT_OBJECT_0: DWORD = 0;
    pub const WAIT_TIMEOUT: DWORD = 0x0000_0102;

    pub const GENERIC_READ: DWORD = 0x8000_0000;
    pub const GENERIC_WRITE: DWORD = 0x4000_0000;
    pub const OPEN_EXISTING: DWORD = 3;
    pub const FILE_FLAG_OVERLAPPED: DWORD = 0x4000_0000;
    pub const FILE_FLAG_FIRST_PIPE_INSTANCE: DWORD = 0x0008_0000;

    pub const PIPE_ACCESS_DUPLEX: DWORD = 0x0000_0003;
    pub const PIPE_TYPE_BYTE: DWORD = 0x0000_0000;
    pub const PIPE_READMODE_BYTE: DWORD = 0x0000_0000;
    pub const PIPE_WAIT: DWORD = 0x0000_0000;
    pub const PIPE_UNLIMITED_INSTANCES: DWORD = 255;

    pub const ERROR_BROKEN_PIPE: DWORD = 109;
    pub const ERROR_PIPE_BUSY: DWORD = 231;
    pub const ERROR_PIPE_CONNECTED: DWORD = 535;
    pub const ERROR_IO_PENDING: DWORD = 997;

    #[repr(C)]
    pub struct OVERLAPPED {
        pub Internal: usize,
        pub InternalHigh: usize,
        pub Offset: u32,
        pub OffsetHigh: u32,
        pub hEvent: HANDLE,
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn CreateNamedPipeW(
            name: LPCWSTR, open_mode: DWORD, pipe_mode: DWORD, max_instances: DWORD,
            out_buf: DWORD, in_buf: DWORD, default_timeout: DWORD, security: *const c_void,
        ) -> HANDLE;
        pub fn ConnectNamedPipe(pipe: HANDLE, overlapped: *mut OVERLAPPED) -> BOOL;
        pub fn CreateFileW(
            name: LPCWSTR, desired_access: DWORD, share_mode: DWORD,
            security: *const c_void, creation: DWORD, flags: DWORD, template: HANDLE,
        ) -> HANDLE;
        pub fn ReadFile(
            file: HANDLE, buf: *mut u8, len: DWORD, read: *mut DWORD, overlapped: *mut OVERLAPPED,
        ) -> BOOL;
        pub fn WriteFile(
            file: HANDLE, buf: *const u8, len: DWORD, written: *mut DWORD, overlapped: *mut OVERLAPPED,
        ) -> BOOL;
        pub fn CancelIoEx(file: HANDLE, overlapped: *mut OVERLAPPED) -> BOOL;
        pub fn GetOverlappedResult(
            file: HANDLE, overlapped: *const OVERLAPPED, transferred: *mut DWORD, wait: BOOL,
        ) -> BOOL;
        pub fn WaitForSingleObject(handle: HANDLE, ms: DWORD) -> DWORD;
        pub fn CreateEventW(
            security: *const c_void, manual_reset: BOOL, initial: BOOL, name: LPCWSTR,
        ) -> HANDLE;
        pub fn CloseHandle(handle: HANDLE) -> BOOL;
        pub fn WaitNamedPipeW(name: LPCWSTR, timeout_ms: DWORD) -> BOOL;
        pub fn GetNamedPipeClientProcessId(pipe: HANDLE, pid: *mut u32) -> BOOL;
        pub fn GetLastError() -> DWORD;
    }

    /// 取最近的 Win32 错误码并转 io::Error。
    pub fn last_error() -> std::io::Error {
        let code = unsafe { GetLastError() };
        std::io::Error::from_raw_os_error(code as i32)
    }

    /// 创建一次性匿名事件（auto-reset；每次 IO 各建一个，用毕即关，
    /// 避免 STREAM 跨线程共享事件的 Send/Send 风险——IO 频率在按键量级，开销可忽略）。
    pub fn create_event() -> std::io::Result<HANDLE> {
        let h = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        if h.is_null() {
            return Err(last_error());
        }
        Ok(h)
    }

    /// Duration → 等待毫秒数（None = 无限等待）。
    pub fn wait_ms(timeout: Option<Duration>) -> DWORD {
        match timeout {
            None => INFINITE,
            Some(d) => d.as_millis().min((INFINITE - 1) as u128) as DWORD,
        }
    }

    use std::time::Duration;
}

#[cfg(windows)]
pub struct Listener {
    name_wide: Vec<u16>,
    /// 下一个待接入的管道实例（accept 时交付，随即补建新实例）。
    next: std::cell::Cell<pipe::HANDLE>,
}

#[cfg(windows)]
pub struct Incoming<'a> {
    listener: &'a Listener,
}

#[cfg(windows)]
impl Listener {
    pub fn bind(path: &Path) -> std::io::Result<Listener> {
        let name_wide = pipe_name_wide(path)?;
        // FIRST_PIPE_INSTANCE：同名管道已存在（另一实例在跑）时报 ACCESS_DENIED，
        // 与 unix bind 已被占用的语义对齐。
        let first = create_pipe_instance(&name_wide, true)?;
        Ok(Listener { name_wide, next: std::cell::Cell::new(first) })
    }

    pub fn incoming(&self) -> Incoming<'_> {
        Incoming { listener: self }
    }
}

#[cfg(windows)]
impl Drop for Listener {
    fn drop(&mut self) {
        unsafe { pipe::CloseHandle(self.next.get()) };
    }
}

#[cfg(windows)]
impl Iterator for Incoming<'_> {
    type Item = std::io::Result<Stream>;

    fn next(&mut self) -> Option<Self::Item> {
        // 槽内哨兵（INVALID）= 上轮补建失败：先补建再 accept（客户端 3s
        // 有界重试窗内通常已恢复；持续失败则逐轮报错不串话）
        if self.listener.next.get() == pipe::INVALID_HANDLE_VALUE {
            match create_pipe_instance(&self.listener.name_wide, false) {
                Ok(h) => self.listener.next.set(h),
                Err(e) => return Some(Err(e)),
            }
        }
        let handle = self.listener.next.get();
        let event = match pipe::create_event() {
            Ok(e) => e,
            Err(e) => return Some(Err(e)),
        };
        let mut ov: pipe::OVERLAPPED = unsafe { std::mem::zeroed() };
        ov.hEvent = event;
        let connected = unsafe { pipe::ConnectNamedPipe(handle, &mut ov) };
        let ok = if connected != 0 {
            true
        } else {
            match unsafe { pipe::GetLastError() } {
                // 等待客户端接入（阻塞语义同 unix accept）
                pipe::ERROR_IO_PENDING => {
                    let w = unsafe { pipe::WaitForSingleObject(event, pipe::INFINITE) };
                    w == pipe::WAIT_OBJECT_0
                }
                // 客户端抢在 ConnectNamedPipe 之前接入：视为已连接
                pipe::ERROR_PIPE_CONNECTED => true,
                _ => false,
            }
        };
        unsafe { pipe::CloseHandle(event) };
        if !ok {
            return Some(Err(pipe::last_error()));
        }
        // 当前实例交付给客户端线程，随即补建下一个实例供后续 accept。
        // **交付在前**：补建失败不得把已连接句柄留在槽里——下个 accept 会被
        // ERROR_PIPE_CONNECTED 短路认领，把上一个客户端的管道串给下一个
        // 客户端（2026-12-09 复核 P2）。补建失败置 INVALID 哨兵，本轮客户端
        // 照常交付，下一轮 accept 开头补建自愈。
        let stream = Stream { handle, read_timeout: std::cell::Cell::new(None) };
        match create_pipe_instance(&self.listener.name_wide, false) {
            Ok(next) => self.listener.next.set(next),
            Err(e) => {
                eprintln!("lingxi-server: 管道实例补建失败（{e}），本轮客户端照常交付");
                self.listener.next.set(pipe::INVALID_HANDLE_VALUE);
                return Some(Ok(stream));
            }
        }
        Some(Ok(stream))
    }
}

/// 创建一个命名管道服务端实例（字节模式、overlapped I/O）。
#[cfg(windows)]
fn create_pipe_instance(name_wide: &[u16], first: bool) -> std::io::Result<pipe::HANDLE> {
    let mut open_mode = pipe::PIPE_ACCESS_DUPLEX | pipe::FILE_FLAG_OVERLAPPED;
    if first {
        open_mode |= pipe::FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let h = unsafe {
        pipe::CreateNamedPipeW(
            name_wide.as_ptr(),
            open_mode,
            pipe::PIPE_TYPE_BYTE | pipe::PIPE_READMODE_BYTE | pipe::PIPE_WAIT,
            pipe::PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0, // 默认等待超时（客户端 WaitNamedPipe 用）
            std::ptr::null(),
        )
    };
    if h == pipe::INVALID_HANDLE_VALUE {
        return Err(pipe::last_error());
    }
    Ok(h)
}

/// 端点路径 → NUL 结尾的宽字符管道名（不带前缀则补 `\\.\pipe\`）。
#[cfg(windows)]
fn pipe_name_wide(path: &Path) -> std::io::Result<Vec<u16>> {
    let s = canonical(path).to_string_lossy().into_owned();
    let mut wide: Vec<u16> = s.encode_utf16().collect();
    wide.push(0);
    Ok(wide)
}

#[cfg(windows)]
pub struct Stream {
    handle: pipe::HANDLE,
    read_timeout: std::cell::Cell<Option<Duration>>,
}

// HANDLE 句柄值本身可跨线程传递（内核对象线程安全）；Event 每次新建不共享。
unsafe impl Send for Stream {}

#[cfg(windows)]
impl Stream {
    pub fn connect(path: &Path) -> std::io::Result<Stream> {
        let name_wide = pipe_name_wide(path)?;
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            let h = unsafe {
                pipe::CreateFileW(
                    name_wide.as_ptr(),
                    pipe::GENERIC_READ | pipe::GENERIC_WRITE,
                    0,
                    std::ptr::null(),
                    pipe::OPEN_EXISTING,
                    pipe::FILE_FLAG_OVERLAPPED,
                    std::ptr::null_mut(),
                )
            };
            if h != pipe::INVALID_HANDLE_VALUE {
                return Ok(Stream { handle: h, read_timeout: std::cell::Cell::new(None) });
            }
            let err = unsafe { pipe::GetLastError() };
            // 管道不存在：立即失败（同 unix connect，不做重试拖慢探测）
            // 实例全忙（ERROR_PIPE_BUSY）：短暂等待重试，覆盖 spawn-then-connect 竞速
            if err == pipe::ERROR_PIPE_BUSY && std::time::Instant::now() < deadline {
                unsafe { pipe::WaitNamedPipeW(name_wide.as_ptr(), 500) };
                continue;
            }
            return Err(std::io::Error::from_raw_os_error(err as i32));
        }
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()> {
        self.read_timeout.set(timeout);
        Ok(())
    }

    /// 连接对端标识（日志用）。
    pub fn peer_label(&self) -> String {
        let mut pid: u32 = 0;
        if unsafe { pipe::GetNamedPipeClientProcessId(self.handle, &mut pid) } != 0 {
            format!("pid:{pid}")
        } else {
            "pipe-client".to_string()
        }
    }

    /// 一次 overlapped 读（带可选超时）。对端断开映射为 Ok(0)（unix read EOF 语义）。
    fn read_with_timeout(&self, buf: &mut [u8], timeout: Option<Duration>) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let event = pipe::create_event()?;
        let mut ov: pipe::OVERLAPPED = unsafe { std::mem::zeroed() };
        ov.hEvent = event;
        let r = unsafe {
            pipe::ReadFile(self.handle, buf.as_mut_ptr(), buf.len() as pipe::DWORD,
                           std::ptr::null_mut(), &mut ov)
        };
        let result = if r != 0 {
            // 立即完成：仍走 GetOverlappedResult 取传输字节数
            overlapped_result(self.handle, &ov)
        } else {
            match unsafe { pipe::GetLastError() } {
                pipe::ERROR_IO_PENDING => {
                    let wait = unsafe { pipe::WaitForSingleObject(event, pipe::wait_ms(timeout)) };
                    match wait {
                        pipe::WAIT_OBJECT_0 => overlapped_result(self.handle, &ov),
                        pipe::WAIT_TIMEOUT => {
                            // 取消本次 IO 并等系统确认完成，之后 OVERLAPPED/event 才可销毁
                            unsafe { pipe::CancelIoEx(self.handle, &mut ov) };
                            let mut dummy: pipe::DWORD = 0;
                            unsafe {
                                pipe::GetOverlappedResult(self.handle, &ov, &mut dummy, 1);
                            }
                            Err(std::io::Error::new(
                                std::io::ErrorKind::TimedOut,
                                "read timeout",
                            ))
                        }
                        _ => Err(pipe::last_error()),
                    }
                }
                code => Err(std::io::Error::from_raw_os_error(code as i32)),
            }
        };
        unsafe { pipe::CloseHandle(event) };
        match result {
            Err(e) if e.raw_os_error() == Some(pipe::ERROR_BROKEN_PIPE as i32) => Ok(0),
            other => other,
        }
    }

    /// overlapped 写，循环写完全部数据（write_all 语义）。
    fn write_all_pipe(&self, mut data: &[u8]) -> std::io::Result<()> {
        while !data.is_empty() {
            let event = pipe::create_event()?;
            let mut ov: pipe::OVERLAPPED = unsafe { std::mem::zeroed() };
            ov.hEvent = event;
            let r = unsafe {
                pipe::WriteFile(self.handle, data.as_ptr(), data.len() as pipe::DWORD,
                                std::ptr::null_mut(), &mut ov)
            };
            let result = if r != 0 {
                overlapped_result(self.handle, &ov)
            } else {
                match unsafe { pipe::GetLastError() } {
                    pipe::ERROR_IO_PENDING => {
                        unsafe { pipe::WaitForSingleObject(event, pipe::INFINITE) };
                        overlapped_result(self.handle, &ov)
                    }
                    code => Err(std::io::Error::from_raw_os_error(code as i32)),
                }
            };
            unsafe { pipe::CloseHandle(event) };
            let n = result?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "named pipe write progress",
                ));
            }
            data = &data[n..];
        }
        Ok(())
    }
}

/// 等待事件已触发的 overlapped 操作取回传输字节数（调用前 wait 必须已返回 OBJECT_0
/// 或操作同步完成）。
#[cfg(windows)]
fn overlapped_result(handle: pipe::HANDLE, ov: &pipe::OVERLAPPED) -> std::io::Result<usize> {
    let mut n: pipe::DWORD = 0;
    if unsafe { pipe::GetOverlappedResult(handle, ov, &mut n, 0) } == 0 {
        return Err(pipe::last_error());
    }
    Ok(n as usize)
}

#[cfg(windows)]
impl Drop for Stream {
    fn drop(&mut self) {
        // CloseHandle 隐式断开连接并释放管道实例（服务端侧复用计数随之归还）
        unsafe { pipe::CloseHandle(self.handle) };
    }
}

#[cfg(windows)]
impl std::io::Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let timeout = self.read_timeout.get();
        self.read_with_timeout(buf, timeout)
    }
}

#[cfg(windows)]
impl std::io::Write for Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.write_all_pipe(buf)?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
