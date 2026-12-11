//! **按需折叠的判据（时间维度）**（2026-12-10 · 附录 O.3）。
//!
//! 过程带只在"有过程"时占高度；思考静默 2 秒 ⇒ 收起为 1 行。
//! 这里判的是**规则本身**：静默阈值必须存在且有限（否则永不收起 ⇒ 违背按需）。

#[test]
fn folding_has_a_finite_silence_threshold() {
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app.rs"),
    )
    .expect("读 app.rs");
    assert!(
        src.contains("process_collapsed = true") && src.contains("from_secs(2)"),
        "折叠必须有**有限静默阈值**：否则过程带永不收起（按需落空）"
    );
}
