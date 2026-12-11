//! **夹具不得再有独立的过程/工具面板**（2026-12-11 · F1 收尾）。
//!
//! 判据：夹具快照构造器里**不得出现** `tags_1` / `trail_1` 节点 id
//! （过程内容已由消息的块承载）。反样本：把面板写回 ⇒ 红。

#[test]
fn the_fixture_has_no_separate_process_panels() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs"))
        .expect("read main.rs");
    // 只看"节点构造"的形态：`"tags_1"` / `"trail_1"` 作为**字符串字面量**出现即算回归。
    assert!(!src.contains("\"tags_1\""), "夹具里仍有 tags_1 面板");
    assert!(!src.contains("\"trail_1\""), "夹具里仍有 trail_1 面板");
}
