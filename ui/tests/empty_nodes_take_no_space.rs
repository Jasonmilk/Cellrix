//! **空的面板不占矩形**（2026-12-11 · 前端修正 F1）。
//!
//! 判据两向：空内容 ⇒ 不画；有内容 ⇒ 照画（不得误伤）。

use cellrix_protocol::{IntentApplier, NodeType};

#[test]
fn an_empty_node_is_skipped_and_a_filled_one_is_not() {
    let empty = IntentApplier::node("a", NodeType::TextPanel, "Status", serde_json::json!({ "text": "" }));
    assert!(cellrix_ui::widgets::is_empty_node(&empty), "空文本 ⇒ 不画");

    let no_branches =
        IntentApplier::node("b", NodeType::StateTree, "会话（0）", serde_json::json!({ "branches": [] }));
    assert!(cellrix_ui::widgets::is_empty_node(&no_branches), "空列表 ⇒ 不画");

    let filled = IntentApplier::node("c", NodeType::TextPanel, "P", serde_json::json!({ "text": "x" }));
    assert!(!cellrix_ui::widgets::is_empty_node(&filled), "有内容 ⇒ 必须画");
}
