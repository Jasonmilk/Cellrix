//! **真链模式不得发夹具快照**（2026-12-11）。
//!
//! 判据打在源码上：`if real_chain { … }` 分支内**不得出现 `snapshot(`**（夹具构造器）。
//! 反样本：把回落写回该分支 ⇒ 红（历史缺陷：上游抖动时屏上出现 `工具`/`过程` 两个夹具面板）。

#[test]
fn the_real_chain_branch_has_no_fixture_snapshot() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs"))
        .expect("read main.rs");
    let start = src.find("if real_chain {").expect("必须存在 real_chain 分支");
    let rest = &src[start..];
    let end = rest.find("\n            } else {").unwrap_or(rest.len().min(1200));
    let block = &rest[..end];
    assert!(
        !block.contains("Snapshot(snapshot("),
        "真链分支里出现了夹具快照（会把两种来源混在一屏）：\n{block}"
    );
}
