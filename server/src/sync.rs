//! 打字数据双机同步合并（`sync-merge` 子命令，2026-11 双机同步轮）。
//!
//! 打字学习数据在 Linux（$XDG_STATE_HOME/lingxi/）与 Windows
//! （%LOCALAPPDATA%\lingxi\）两侧各自落盘积累，本模块做幂等合并：
//! 外来目录（另一侧导出的同步数据）+ 本地 → 并集写回本地（先留 .bak），
//! 并把合并结果导出到指定目录供另一侧拉回。
//!
//! 合并语义（幂等：同一对输入重复合并结果不变，重复同步不翻倍）:
//!   learned.dict.yaml  键=(词, 规范化拼音[保留撇号，与 observe 同口径；
//!                      2026-12-09 起列存规范键，"xi'an" 与 "xian" 各成
//!                      一键——旧口径剥撇号强归一会把墙后学习拍平失活])，
//!                      次数取两侧较大值；拼音列由 segment 统一重导出；最后
//!                      更新日跟次数走（次数相同取较新）
//!
//! 历史注记：memory.jsonl（P2 用户记忆 few-shot）原在同步清单里，
//! 2026-11-28 随 ⇥ 续写撤除出清（FEATURES §4 A14）——其唯一 LLM 消费方
//! 就是续写 prompt，检索代码随之整删。
//!
//! 纯文件层操作，不含在线守卫（main.rs 入口先拒在线 server——内存学习计数
//! 会把合并结果覆盖写回，与 learn-clear 离线路径同一红线）。

use crate::learn::{self, Counts};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

/// 一次合并的统计（CLI 打印 / 测试断言）。
#[derive(Debug, Default, PartialEq)]
pub struct MergeReport {
    /// 外来侧是否有 learned.dict.yaml（false = 仅导出）
    pub learned_merged: bool,
    /// 外来带来的新键数 / 被外来更大值更新的键数 / 合并后总条数
    pub learned_added: usize,
    pub learned_updated: usize,
    pub learned_total: usize,
}

/// learned 合并: 本地 + 外来（文件缺失按空）。返回 (合并计数表, 新增键数, 更新键数)。
/// 次数取 max——max 天然幂等。最后更新日跟次数走：次数取谁的就带谁的日期，
/// 次数相同取较新——过期导出带回的旧高计数因此带着旧日期，下次播种按半衰期
/// 照常衰减，不会借同步"复活"。
fn merge_learned(
    local_path: &Path,
    remote_path: &Path,
) -> io::Result<(Counts, usize, usize)> {
    let mut counts: Counts = HashMap::new();
    if let Ok(entries) = learn::read_learned(local_path) {
        for (word, py, c, day) in entries {
            counts.insert((learn::learn_key(&py), word), (c, day));
        }
    }
    let mut added = 0usize;
    let mut updated = 0usize;
    if let Ok(entries) = learn::read_learned(remote_path) {
        for (word, py, c, day) in entries {
            let key = (learn::learn_key(&py), word);
            match counts.get_mut(&key) {
                Some(e) if c > e.0 => {
                    *e = (c, day);
                    updated += 1;
                }
                Some(e) if c == e.0 => e.1 = e.1.max(day),
                Some(_) => {}
                None => {
                    counts.insert(key, (c, day));
                    added += 1;
                }
            }
        }
    }
    Ok((counts, added, updated))
}

/// 覆盖本地文件前留 .bak（learned.dict.yaml.bak；与 write_learned 的
/// yaml.tmp 同一 with_extension 惯式）。
fn backup(path: &Path, last_ext: &str) {
    if path.exists() {
        let _ = fs::copy(path, path.with_extension(last_ext));
    }
}

/// `sync-merge <外来目录> <导出目录>` 主入口。本地路径取 LINGXI_LEARNED_PATH
/// （缺省生产路径）；外来目录缺文件时只导出本地（纯导出，不动本地文件）。
/// 合并写回本地（先 .bak）+ 导出到 out_dir。
pub fn run_sync_merge(in_dir: &Path, out_dir: &Path) -> io::Result<MergeReport> {
    let learn_cfg = learn::Config::from_env();
    merge_files(&learn_cfg.learned_path, in_dir, out_dir)
}

/// 纯文件层合并（run_sync_merge 的壳 + 测试入口）：显式传路径，不读环境变量。
pub fn merge_files(learned_local: &Path, in_dir: &Path, out_dir: &Path) -> io::Result<MergeReport> {
    let mut rep = MergeReport::default();
    fs::create_dir_all(out_dir)?;
    if let Some(dir) = learned_local.parent() {
        fs::create_dir_all(dir)?;
    }

    // ---- learned ----
    let remote_learned = in_dir.join("learned.dict.yaml");
    if remote_learned.exists() {
        let (counts, added, updated) = merge_learned(learned_local, &remote_learned)?;
        let entries = learn::dated_entries_of(&counts);
        rep = MergeReport {
            learned_merged: true,
            learned_added: added,
            learned_updated: updated,
            learned_total: entries.len(),
        };
        backup(learned_local, "yaml.bak");
        learn::write_learned(learned_local, &entries)?;
        learn::write_learned(&out_dir.join("learned.dict.yaml"), &entries)?;
    } else if learned_local.exists() {
        rep.learned_total = learn::read_learned(learned_local).map(|v| v.len()).unwrap_or(0);
        fs::copy(learned_local, out_dir.join("learned.dict.yaml"))?;
    }
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn tmp_dir(tag: &str) -> std::path::PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lingxi-sync-{tag}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 4 列学习文件体（走 write_learned 同款头；测试只关心数据行）。
    fn write_learned_rows(path: &Path, rows: &[(&str, &str, u32, &str)]) {
        let mut body = String::from("---\n...\n");
        for (w, p, c, d) in rows {
            body.push_str(&format!("{w}\t{p}\t{c}\t{d}\n"));
        }
        fs::write(path, body).unwrap();
    }

    fn read_export_learned(dir: &Path) -> Vec<(String, String, u32, i64)> {
        learn::read_learned(&dir.join("learned.dict.yaml")).unwrap()
    }

    // ---- learned: max 合并 + 幂等 ----

    #[test]
    fn learned_merge_takes_max_and_idempotent() {
        let base = tmp_dir("learn-max");
        let (local, out) = (base.join("learned.dict.yaml"), base.join("out"));
        write_learned_rows(&local, &[("实践", "shi jian", 5, "2026-11-01")]);
        let remote = base.join("from-win");
        fs::create_dir_all(&remote).unwrap();
        write_learned_rows(
            &remote.join("learned.dict.yaml"),
            &[("实践", "shi jian", 3, "2026-11-10"), ("开源", "kai yuan", 2, "2026-11-10")],
        );
        let rep1 = merge_files(&local, &remote, &out).unwrap();
        assert_eq!(rep1.learned_added, 1, "开源 是新键");
        assert_eq!(rep1.learned_updated, 0, "本地 5 > 外来 3，不算更新");
        assert_eq!(rep1.learned_total, 2);
        let merged: Vec<u32> = read_export_learned(&out).iter().map(|(_w, _p, c, _d)| *c).collect();
        assert!(merged.contains(&5), "实践取 max(5,3)=5");
        assert!(merged.contains(&2), "开源采纳外来 2");

        // 同一对输入重跑：零新增零更新（幂等，重复同步不翻倍）
        let rep2 = merge_files(&local, &remote, &out).unwrap();
        assert_eq!(
            (rep2.learned_added, rep2.learned_updated),
            (0, 0),
            "幂等: 第二次合并无变化"
        );
    }

    #[test]
    fn learned_merge_keeps_apostrophe_key_distinct() {
        // 2026-12-09 起撇号键与连写键是两个键（旧口径剥撇号强归一，会把
        // xi'an 的墙后学习拍平成 xian 失活）；旧口径外来行（py 列带撇号的
        // 历史文件）同样按原样成键。
        let base = tmp_dir("learn-apos");
        let (local, out) = (base.join("learned.dict.yaml"), base.join("out"));
        write_learned_rows(&local, &[("西安", "xian", 3, "2026-11-01")]);
        let remote = base.join("from-win");
        fs::create_dir_all(&remote).unwrap();
        write_learned_rows(
            &remote.join("learned.dict.yaml"),
            &[("西安", "xi'an", 7, "2026-11-10")],
        );
        let rep = merge_files(&local, &remote, &out).unwrap();
        assert_eq!(
            (rep.learned_added, rep.learned_updated, rep.learned_total),
            (1, 0, 2),
            "xi'an 与 xian 各成一键，两行都留"
        );
        let got = read_export_learned(&out);
        assert!(got.iter().any(|(w, p, c, _)| w == "西安" && p == "xi'an" && *c == 7));
        assert!(got.iter().any(|(w, p, c, _)| w == "西安" && p == "xian" && *c == 3));
    }

    #[test]
    fn learned_merge_walled_key_roundtrip() {
        // 规范键行（新口径）两侧同键合并取 max + 幂等；键带撇号原样落盘
        let base = tmp_dir("learn-wall");
        let (local, out) = (base.join("learned.dict.yaml"), base.join("out"));
        write_learned_rows(&local, &[("西安", "xi'an", 3, "2026-11-01")]);
        let remote = base.join("from-win");
        fs::create_dir_all(&remote).unwrap();
        write_learned_rows(
            &remote.join("learned.dict.yaml"),
            &[("西安", "xi'an", 7, "2026-11-10")],
        );
        let rep = merge_files(&local, &remote, &out).unwrap();
        assert_eq!((rep.learned_added, rep.learned_updated, rep.learned_total), (0, 1, 1));
        assert_eq!(
            read_export_learned(&out),
            vec![("西安".into(), "xi'an".into(), 7, learn::days_from_civil(2026, 11, 10))]
        );
        let rep2 = merge_files(&local, &remote, &out).unwrap();
        assert_eq!((rep2.learned_added, rep2.learned_updated), (0, 0), "幂等");
    }

    #[test]
    fn learned_merge_adopts_remote_when_local_missing() {
        let base = tmp_dir("learn-adopt");
        let local = base.join("learned.dict.yaml"); // 不存在
        let remote = base.join("from-win");
        fs::create_dir_all(&remote).unwrap();
        write_learned_rows(&remote.join("learned.dict.yaml"), &[("开源", "kai yuan", 2, "2026-11-10")]);
        let out = base.join("out");
        let rep = merge_files(&local, &remote, &out).unwrap();
        assert_eq!(rep.learned_total, 1);
        assert!(local.exists(), "本地缺失时采纳外来数据落盘");
        assert_eq!(read_export_learned(&out).len(), 1);
    }

    /// 最后更新日跟次数走：次数取谁的就带谁的日期，次数相同取较新。过期导出
    /// 带回的旧高计数因此带着旧日期，下次播种按半衰期照常衰减，不会借同步复活。
    #[test]
    fn learned_merge_carries_dates() {
        let base = tmp_dir("learn-dates");
        let d = |m: u32, day: u32| learn::days_from_civil(2026, m, day);
        let (local, out) = (base.join("learned.dict.yaml"), base.join("out"));
        write_learned_rows(
            &local,
            &[
                ("丁", "ding", 4, "2026-11-20"), // 次数相同、本地日期更新 → 保本地
                ("乙", "yi", 3, "2026-11-01"),  // 外来次数更大 → 取外来日期
                ("丙", "bing", 4, "2026-11-01"), // 次数相同 → 取较新
                ("甲", "jia", 5, "2026-11-01"), // 本地次数更大 → 保本地
            ],
        );
        let remote = base.join("from-win");
        fs::create_dir_all(&remote).unwrap();
        write_learned_rows(
            &remote.join("learned.dict.yaml"),
            &[
                ("丁", "ding", 4, "2026-11-05"),
                ("乙", "yi", 7, "2026-11-10"),
                ("丙", "bing", 4, "2026-11-10"),
                ("开源", "kai yuan", 2, "2026-11-10"),
            ],
        );
        let rep = merge_files(&local, &remote, &out).unwrap();
        assert_eq!((rep.learned_added, rep.learned_updated, rep.learned_total), (1, 1, 5));
        let mut got = read_export_learned(&out);
        got.sort_by(|a, b| a.0.cmp(&b.0));
        let row = |w: &str, p: &str, c: u32, day: i64| (w.into(), p.into(), c, day);
        assert_eq!(
            got,
            vec![
                row("丁", "ding", 4, d(11, 20)),
                row("丙", "bing", 4, d(11, 10)),
                row("乙", "yi", 7, d(11, 10)),
                row("开源", "kaiyuan", 2, d(11, 10)),
                row("甲", "jia", 5, d(11, 1)),
            ]
        );
        let mut local_rows = learn::read_learned(&local).unwrap();
        local_rows.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(local_rows, got, "本地与导出同款");

        // 幂等：同一对输入重跑零变化（日期规则本身对称）
        let rep2 = merge_files(&local, &remote, &out).unwrap();
        assert_eq!((rep2.learned_added, rep2.learned_updated), (0, 0));
        let mut again = read_export_learned(&out);
        again.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(again, got);
    }

    // ---- learned: 仅导出（外来无文件不动本地）----

    #[test]
    fn export_only_when_no_remote() {
        let base = tmp_dir("export-only");
        let local = base.join("learned.dict.yaml");
        write_learned_rows(&local, &[("实践", "shi jian", 5, "2026-11-01")]);
        let before = fs::read_to_string(&local).unwrap();
        let empty_in = base.join("empty-in");
        fs::create_dir_all(&empty_in).unwrap();
        let out = base.join("out");
        let rep = merge_files(&local, &empty_in, &out).unwrap();
        assert!(!rep.learned_merged);
        assert_eq!(rep.learned_total, 1);
        assert_eq!(fs::read_to_string(&local).unwrap(), before, "本地文件逐字节不变");
        assert!(out.join("learned.dict.yaml").exists(), "导出在场");
    }
}
