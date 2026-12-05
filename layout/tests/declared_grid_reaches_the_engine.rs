//! **声明的 grid 必须真的到达布局引擎**（2026-12-06）。
//!
//! 现场：`cli` 的离屏 `snapshot` 传 `manifest: None`；TUI 的 `renderer.render(f, snap, None, …)` 同样丢掉它。
//! 后果：声明过的区域从未生效，屏幕一直是隐式三槽（侧栏 / 主区 / 底栏），而"看起来差不多"掩盖了它。
//!
//! 本判据**在进程内**造快照 + manifest，直接问引擎要槽位 —— 不依赖任何二进制，
//! 因此在单仓 / 无 `.git` / 无兄弟仓的 CI 里同样成立（此前那版依赖 `mock-agent` 二进制，**CI 模拟里红**）。

use cellrix_layout::{LayoutConfig, LayoutEngine, LayoutRequest};
use cellrix_protocol::{
    CapabilityManifest, GridDefinition, GridSlot, IntentApplier, LayoutHints, NodeType,
    SlotConstraint,
};

fn four_regions() -> GridDefinition {
    fn slot(id: &str, constraint: SlotConstraint) -> GridSlot {
        GridSlot { id: id.into(), constraint, columns: vec![] }
    }
    GridDefinition {
        rows: vec![
            GridSlot {
                id: "middle".into(),
                constraint: SlotConstraint::Percentage(100.0),
                columns: vec![
                    slot("sidebar", SlotConstraint::Percentage(25.0)),
                    slot("conversation", SlotConstraint::Percentage(75.0)),
                ],
            },
            slot("trajectory", SlotConstraint::FixedLines(6)),
            slot("chat", SlotConstraint::FixedLines(3)),
        ],
    }
}

fn snapshot_with_four_nodes() -> cellrix_protocol::SemanticSnapshot {
    let mut snap = IntentApplier::snapshot("ready");
    for (id, ty, label, slot) in [
        ("tree_1", NodeType::StateTree, "Tree", "sidebar"),
        ("text_1", NodeType::TextPanel, "Conversation", "conversation"),
        ("trail_1", NodeType::TextPanel, "Trajectory", "trajectory"),
        ("button_1", NodeType::ActionButton, "Send", "chat"),
    ] {
        let mut n = IntentApplier::node(id, ty, label, serde_json::json!({"text": label}));
        IntentApplier::set_slot_binding(&mut n, Some(slot.into()));
        IntentApplier::push_node(&mut snap, n);
    }
    snap
}

#[test]
fn the_declared_slots_are_the_slots_that_get_laid_out() {
    let manifest = CapabilityManifest {
        agent_name: "four-regions".into(),
        version: "0".into(),
        actions: vec![],
        layout_hints: Some(LayoutHints {
            preferred_panels: vec![],
            grid: Some(four_regions()),
        }),
    };
    let mut engine = LayoutEngine::new();
    let out = engine
        .compute(&LayoutRequest {
            snapshot: snapshot_with_four_nodes(),
            manifest: Some(manifest),
            terminal_width: 100,
            terminal_height: 30,
            zen_focus_node_id: None,
            active_overrides: std::collections::HashMap::new(),
            config: LayoutConfig::default(),
        })
        .expect("四区必须算得出来");

    let ids: Vec<&str> = out.slot_rects.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, vec!["sidebar", "conversation", "trajectory", "chat"], "槽位必须是声明的那四个");

    // 侧栏声明 25% ⇒ 第 27 列属于 conversation（隐式下侧栏 30% ⇒ 会落在 sidebar）
    let at = |id: &str| {
        out.node_rects
            .iter()
            .find(|(n, _)| n == id)
            .map(|(_, r)| (*r))
            .expect("每个节点都必须有矩形")
    };
    let sidebar = at("tree_1");
    let conversation = at("text_1");
    assert_eq!(sidebar.width, 25, "侧栏宽度 = 声明值 25%");
    assert_eq!(conversation.x, 25, "conversation 从第 25 列开始");

    // 反样本：不给 manifest ⇒ 退回隐式三槽（这条就是当初的真缺陷）
    let out_implicit = engine
        .compute(&LayoutRequest {
            snapshot: snapshot_with_four_nodes(),
            manifest: None,
            terminal_width: 100,
            terminal_height: 30,
            zen_focus_node_id: None,
            active_overrides: std::collections::HashMap::new(),
            config: LayoutConfig::default(),
        })
        .expect("隐式也应当算得出来");
    let implicit_ids: Vec<&str> = out_implicit.slot_rects.iter().map(|(id, _)| id.as_str()).collect();
    assert!(
        !implicit_ids.contains(&"trajectory"),
        "不给 manifest 时不该出现声明区（实得 {implicit_ids:?}）"
    );
}
