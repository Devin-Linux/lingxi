//! 词库路径与加载顺序，cli / server 共用。

use crate::Engine;
use std::path::PathBuf;

/// unix 默认词库目录（install.sh 的落点，保持既有行为）；
/// windows 在 LOCALAPPDATA 不可用时仅作报错信息里的兜底展示。
pub const DICT_DIR: &str = "/home/dw/.local/share/lingxi/cn_dicts";

/// 词库目录解析：`LINGXI_DICT_DIR` 环境变量优先（双平台；换机/测试用），
/// unix 落 XDG data home（$XDG_DATA_HOME / ~/.local/share）——不再硬编码
/// /home/dw（ROADMAP §3.2 / P1#4），windows 用 %LOCALAPPDATA%\lingxi\cn_dicts。
/// `DICT_DIR` 常量仅留作 HOME 缺失时的兜底展示。
pub fn dict_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("LINGXI_DICT_DIR") {
        return PathBuf::from(d);
    }
    #[cfg(unix)]
    {
        xdg_data_home().join("lingxi").join("cn_dicts")
    }
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(|d| PathBuf::from(d).join("lingxi").join("cn_dicts"))
            .unwrap_or_else(|| PathBuf::from(DICT_DIR))
    }
}

/// XDG data home：$XDG_DATA_HOME 优先，缺省 $HOME/.local/share。
/// （仅 unix 编译——windows 侧用 %LOCALAPPDATA%，无调用者）
#[cfg(unix)]
fn xdg_data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
        })
}

/// 项目级覆盖词库，运行时解析。A18（2026-12-06）起改**双文件合并**：
/// 候选窗置顶（override_boost）把个人提权词写进数据目录 overrides，与
/// 项目级 repo data/ overrides 并存——旧单文件口径下数据目录文件一旦出现
/// 就会遮蔽 built_in（灵犀/滆湖/多氟多等项目级词条丢失），故两个都挂载，
/// 数据目录在前=个人数据优先（load_dir 的 (词,音节) 先加载者优先语义下
/// 自然合并）。
/// 1. `LINGXI_OVERRIDES` 环境变量显式指定 = 单文件口径不变（测试/换机用；
///    E2E 隔离与 override_boost 写盘落点都跟随此口径）；
/// 2. 平台数据目录 overrides.dict.yaml（unix $XDG_DATA_HOME/lingxi/，
///    windows %LOCALAPPDATA%\lingxi\——个人置顶写入落点）在前；
/// 3. 编译期 CARGO_MANIFEST_DIR 相对路径（本机构建=本机部署的 unix 现役
///    项目级文件）在后兜底。
/// 列表可空：不挂覆盖词库（load_dir 对缺失条目本就静默跳过）。
pub fn override_dicts() -> Vec<PathBuf> {
    if let Some(p) = std::env::var_os("LINGXI_OVERRIDES") {
        return vec![PathBuf::from(p)];
    }
    let mut v = Vec::new();
    let data = platform_data_home().join("lingxi").join("overrides.dict.yaml");
    if data.exists() {
        v.push(data);
    }
    let built_in = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/overrides.dict.yaml");
    if built_in.exists() {
        v.push(built_in);
    }
    v
}

/// 个人 overrides 的写盘落点（A18 override_boost 用）。**恒定=数据目录**
/// overrides.dict.yaml（首次写入时创建，创建后 override_dicts() 自动挂上、
/// 双文件合并生效）；仅 `LINGXI_OVERRIDES` env 显式指定时跟随 env 文件
/// （E2E 隔离口径）。**绝不能落到 built_in**——首版实现用
/// override_dicts().first() 在"只有 built_in 存在"时把个人置顶词写进了
/// repo 项目级文件（2026-12-06 实测踩坑即改）：个人数据与项目级词条
/// 必须分层，写盘落点与加载列表是两件事。
pub fn override_write_target() -> PathBuf {
    if let Some(p) = std::env::var_os("LINGXI_OVERRIDES") {
        return PathBuf::from(p);
    }
    platform_data_home().join("lingxi").join("overrides.dict.yaml")
}

/// 平台用户数据根目录：unix = XDG data home，windows = %LOCALAPPDATA%
/// （与 dict_dir 的落点规则同族；core 层不依赖 server/src/paths.rs）。
fn platform_data_home() -> PathBuf {
    #[cfg(unix)]
    {
        xdg_data_home()
    }
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DICT_DIR))
    }
}

/// 系统词库加载顺序（优先级从高到低；覆盖词库由 override_dicts() 运行时
/// 解析后排在最前，缺失自动跳过）。
/// 2026-11-22 词库 v2 整合轮（npu-local-llm-task.md §12，一次性构建脚本
/// 产物）：8 文件合并去重（(词,归一音节) 先加载者优先语义原样保留）+ 坏
/// 音节行剔除 + learned 高频词/overrides 固化。两层结构：
/// - core   = 8105+base+ext+tencent+others 顺序合并 + 个人固化层（尾部追加，
///            优先级高于 community）；
/// - community = 41448+sogou_extra（搜狗仅个人两机自用，不进分享包）。
/// 历史注记：v1 的 corrections.dict.yaml（rime-frost 错音影子压制）在 v2
/// 中不再单独加载——其 159 条 (词,错音) 键与 community 层零碰撞（构建脚本
/// 实测），错音目标实居 corrections 之前的文件层，影子压制从未生效，故
/// v2 直接不载入；corrections 文件本体不入仓（仅存于本地词库备份）。
pub const SYSTEM_DICTS: &[&str] = &[
    "core.dict.yaml",
    "community.dict.yaml",
];

/// 校验词库目录至少有一个系统词库文件（覆盖词库不算）。
fn validate_dict_dir(dir: &std::path::Path) -> Result<(), String> {
    let present = SYSTEM_DICTS
        .iter()
        .filter(|name| dir.join(name).exists())
        .count();
    if present == 0 {
        return Err(format!(
            "词库目录 {} 下没有任何系统词库文件（期望 core/community.dict.yaml）；\
             请先安装词库，或检查 DICT_DIR 配置",
            dir.display()
        ));
    }
    Ok(())
}

/// 按默认配置加载引擎。
///
/// 系统词库一个都不在时必须报错：`Dictionary::load_dir` 对缺失文件是静默跳过，
/// 只装覆盖词库也能"成功"启动，结果是几乎所有拼音都查不到候选（本轮实测踩坑：
/// 旧 server 二进制指向已删除的 /usr/lib/windinput 路径，只剩 1-2 条候选）。
pub fn load_engine() -> Result<(Engine, u128), String> {
    let dir = dict_dir();
    validate_dict_dir(&dir)?;
    // 覆盖词库排最前（优先级最高；A18 起双文件合并，数据目录在前）。
    // PathBuf→String 容忍非 UTF-8 路径的 lossy 降级（load_dir 按存在性跳过，
    // 坏名最多不生效，不影响系统词库）。
    let override_str: Vec<String> = override_dicts()
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let mut order: Vec<&str> = override_str.iter().map(|s| s.as_str()).collect();
    order.extend_from_slice(SYSTEM_DICTS);
    Engine::load(dir, &order)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 覆盖词库运行时解析：env 显式指定=单文件口径（E2E/boost 写盘落点跟随）；
    /// 无 env 时本仓库内构建（data/ 在场）= 数据目录文件（若存在）在前 +
    /// 编译期项目级文件在后，双文件合并。env 操作进程全局——测试内还原。
    #[test]
    fn override_dicts_env_wins_and_built_in_present() {
        let old = std::env::var_os("LINGXI_OVERRIDES");
        std::env::set_var("LINGXI_OVERRIDES", "/tmp/lingxi-ovr-test.yaml");
        assert_eq!(
            override_dicts(),
            vec![PathBuf::from("/tmp/lingxi-ovr-test.yaml")],
            "LINGXI_OVERRIDES 显式指定=单文件口径"
        );
        assert_eq!(override_write_target(), PathBuf::from("/tmp/lingxi-ovr-test.yaml"),
            "env 口径下写盘落点=env 文件（E2E 隔离）");
        std::env::remove_var("LINGXI_OVERRIDES");
        let v = override_dicts();
        assert!(
            v.iter().any(|p| p.ends_with("data/overrides.dict.yaml")),
            "仓库 data/overrides.dict.yaml 在场，应挂编译期路径: {v:?}"
        );
        match old {
            Some(v) => std::env::set_var("LINGXI_OVERRIDES", v),
            None => std::env::remove_var("LINGXI_OVERRIDES"),
        }
    }

    #[test]
    fn empty_dict_dir_is_an_error() {
        let dir = std::env::temp_dir().join(format!(
            "lingxi-config-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let err = validate_dict_dir(&dir).unwrap_err();
        assert!(err.contains("没有任何系统词库"), "{err}");
        // 只要有一个系统词库文件就放行（内容合法性由 Dictionary::parse 负责）
        std::fs::write(dir.join("core.dict.yaml"), "---\n...\n").unwrap();
        assert!(validate_dict_dir(&dir).is_ok());
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
#[cfg(unix)]
mod xdg_tests {
    use super::*;

    /// S3.2: unix 兜底落 XDG data home（不再硬编码 /home/dw）。
    /// env 操作有进程全局效应——全程设在单测试内、结束前还原。
    #[cfg(unix)]
    #[test]
    fn dict_dir_uses_xdg_data_home() {
        let old = std::env::var_os("XDG_DATA_HOME");
        let old_home = std::env::var_os("HOME");
        std::env::remove_var("LINGXI_DICT_DIR");
        std::env::set_var("XDG_DATA_HOME", "/tmp/lingxi-xdg-test/share");
        assert_eq!(
            dict_dir(),
            std::path::PathBuf::from("/tmp/lingxi-xdg-test/share/lingxi/cn_dicts")
        );
        std::env::remove_var("XDG_DATA_HOME");
        let home = old_home.clone().unwrap_or_default();
        let _ = std::env::set_var("HOME", home.clone());
        assert_eq!(
            dict_dir(),
            std::path::PathBuf::from(home).join(".local/share/lingxi/cn_dicts")
        );
        // 还原现场
        match old {
            Some(v) => std::env::set_var("XDG_DATA_HOME", v),
            None => {}
        }
        if let Some(h) = old_home {
            std::env::set_var("HOME", h);
        }
    }
}
