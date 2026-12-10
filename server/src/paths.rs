//! 平台数据目录：unix = XDG 基准（既有行为，逐字节不变），windows = %LOCALAPPDATA%。
//!
//! 约定：各配置文件的 LINGXI_* 环境变量永远优先（在各自 Config::from_env 里检查）；
//! 本模块只负责"未显式配置时的落点"。调用方统一以 `.join("lingxi").join(<文件>)`
//! 拼接，两侧产物形如：
//!   unix     ~/.local/state/lingxi/commits.log
//!   windows  %LOCALAPPDATA%\lingxi\commits.log

use std::path::PathBuf;

/// 状态数据根目录：XDG_STATE_HOME / ~/.local/state / %LOCALAPPDATA%。
pub fn state_dir() -> PathBuf {
    #[cfg(unix)]
    {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
            })
    }
    #[cfg(windows)]
    {
        local_appdata()
    }
}

/// 用户数据根目录：XDG_DATA_HOME / ~/.local/share / %LOCALAPPDATA%。
pub fn data_dir() -> PathBuf {
    #[cfg(unix)]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
            })
    }
    #[cfg(windows)]
    {
        local_appdata()
    }
}

/// 用户配置根目录：XDG_CONFIG_HOME / ~/.config / %LOCALAPPDATA%。
/// 与 band.json（扩展侧读）同目录族；云端兜底链 cloud-llm.conf 落此
/// （server/src/llm_chain.rs）。
pub fn config_dir() -> PathBuf {
    #[cfg(unix)]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
            })
    }
    #[cfg(windows)]
    {
        local_appdata()
    }
}

/// Windows 兜底链：LOCALAPPDATA → USERPROFILE\AppData\Local → 当前目录。
#[cfg(windows)]
fn local_appdata() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|h| PathBuf::from(h).join("AppData").join("Local"))
        })
        .unwrap_or_else(|| PathBuf::from("."))
}
