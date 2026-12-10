//! **出现条件的两向判据**（2026-12-09）：条件不成立 ⇒ 节点不参与布局，且**被记名计数**。
//!
//! 反样本（必须红）：条件不成立却仍被布局 ⇒ 这条会红。
//! 另一向：条件不成立而**没被计数** ⇒ 同样红（"隐藏"必须可见，否则等于静默丢弃）。

use cellrix_layout::{LayoutConfig, LayoutEngine, LayoutRequest};
use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};

fn snap(skipped: u64) -> SemanticSnapshot {
    // metrics 是快照自带事实：用 wire 构造（`set_metrics` 是 crate 内部的）。
    let mut s: SemanticSnapshot = serde_json::from_value(serde_json::json!({
        "epoch_time": 0u64,
        "status": "ready",
        "metrics": { "skipped": skipped },
    }))
    .expect("snapshot wire");
    IntentApplier::push_node(
        &mut s,
        IntentApplier::node("plain", NodeType::TextPanel, "Plain", serde_json::json!({ "text": "x" })),
    );
    IntentApplier::push_node(
        &mut s,
        IntentApplier::node(
            "only-when-skipped",
            NodeType::TextPanel,
            "Skipped",
            serde_json::json!({ "text": "y", "when": { "field": "skipped", "op": ">", "value": 0 } }),
        ),
    );
    s
}

fn layout(s: &SemanticSnapshot) -> cellrix_layout::LayoutOutput {
    let mut engine = LayoutEngine::new();
    let cfg = LayoutConfig::default();
    engine
        .compute(&LayoutRequest {
            snapshot: s.clone(),
            config: cfg,
            terminal_width: 100,
            terminal_height: 30,
            manifest: None,
            zen_focus_node_id: None,
            active_overrides: std::collections::HashMap::new(),
        })
        .expect("layout")
}

#[test]
fn a_false_condition_hides_the_node_and_the_hiding_is_counted() {
    let hidden_case = layout(&snap(0));
    assert!(
        hidden_case.node_rects.iter().all(|(id, _)| id != "only-when-skipped"),
        "skipped=0 ⇒ 条件不成立，不得布局"
    );
    assert_eq!(
        hidden_case.hidden_nodes,
        vec!["only-when-skipped".to_string()],
        "隐藏必须被记名（否则与'没声明'读数相同）"
    );

    let shown_case = layout(&snap(3));
    assert!(
        shown_case.node_rects.iter().any(|(id, _)| id == "only-when-skipped"),
        "skipped=3 ⇒ 条件成立，必须布局"
    );
    assert!(shown_case.hidden_nodes.is_empty(), "没有隐藏项 ⇒ 计数为 0");
}
