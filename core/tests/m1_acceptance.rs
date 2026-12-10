//! M1 验收：真实词库上的用例（docs/history/HANDOVER.md，git 历史，验收标准 #2）。
//! 用例表单一来源 = lingxi_core::M1_CASES（lingxi-server --check 同享）。
//! 词库目录不存在时跳过（CI / 无词库机器；目录解析见 core::config::dict_dir，
//! 可用 LINGXI_DICT_DIR 指向任意安装位置）——跳过必须打日志，不允许静默。
//! （2026-12-09 复核 P1：旧守卫只认 v1 的 8105.dict.yaml，2026-11-22 词库
//! v2 整合轮起本用例在两台机上都静默跳过，验收用例从未实跑。）

use lingxi_core::config;
use lingxi_core::M1_CASES;
use std::path::Path;

#[test]
fn m1_twelve_cases_top1() {
    let mut dir = config::dict_dir();
    let have = |d: &Path| config::SYSTEM_DICTS.iter().any(|f| d.join(f).exists());
    if !have(&dir) {
        // 仓库同级词库池兜底（win 现役实体 lingxi-dicts 与仓库同级；
        // LINGXI_DICT_DIR 未设且数据目录无词库时退而求其次）
        let sib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lingxi-dicts");
        if have(&sib) {
            dir = sib;
            std::env::set_var("LINGXI_DICT_DIR", &dir);
        }
    }
    if !have(&dir) {
        eprintln!(
            "跳过: 词库目录 {} 下没有 {:?}（设 LINGXI_DICT_DIR 指向安装位置）",
            dir.display(),
            config::SYSTEM_DICTS
        );
        return;
    }
    let (engine, load_ms) = config::load_engine().expect("词库加载失败");
    eprintln!("词库: {} 条, 加载 {} ms", engine.total(), load_ms);
    for (input, expect) in M1_CASES {
        let cands = engine.query(input, 10);
        let top = cands.first().map(|c| c.text.as_str()).unwrap_or("(空)");
        assert_eq!(top, *expect, "输入 {input:?} 第一名应为 {expect:?}，全部候选: {:?}",
            cands.iter().map(|c| c.text.as_str()).collect::<Vec<_>>());
    }
}
