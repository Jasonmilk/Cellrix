//! **同一槽位的多个节点必须各有矩形，且不重叠、宽度守恒**（2026-12-06）。
//!
//! 背景：渲染器曾只画 `active_node_per_slot` 一个 ⇒ 同槽的第二个节点被静默吞掉
//! （`ui/tests/tag_strip_renders_as_labels.rs` 那条判据先红后绿）。
//! 渲染侧已经修好；**这一条把规则钉在布局侧**——两端都有判据，才不会一边改回去。
//!
//! 判据：① 两个节点矩形都非空；② 互不重叠；③ 宽度之和 == 槽宽；④ 次序确定（按节点 id）。

use cellrix_layout::{LayoutConfig, LayoutEngine, LayoutRequest};
use cellrix_protocol::{CapabilityManifest, GridDefinition, GridSlot, IntentApplier, LayoutHints, NodeType, SlotConstraint};

fn snap() -> cellrix_protocol::SemanticSnapshot {
    let mut s = IntentApplier::snapshot("ready");
    for (id, label) in [("z_plan", "过程"), ("a_tags", "工具")] {
        let mut n = IntentApplier::node(id, NodeType::TextPanel, label, serde_json::json!({"text": label}));
        IntentApplier::set_slot_binding(&mut n, Some("main".into()));
        IntentApplier::push_node(&mut s, n);
    }
    s
}

#[test]
fn two_nodes_in_one_slot_get_disjoint_rectangles_that_fill_it() {
    let manifest = CapabilityManifest {
        agent_name: "t".into(),
        version: "0".into(),
        actions: vec![],
        layout_hints: Some(LayoutHints {
            preferred_panels: vec![],
            grid: Some(GridDefinition { rows: vec![GridSlot { id: "main".into(), constraint: SlotConstraint::Percentage(100.0), columns: vec![] }] }),
        }),
    };
    let mut engine = LayoutEngine::new();
    let out = engine
        .compute(&LayoutRequest {
            snapshot: snap(),
            manifest: Some(manifest),
            terminal_width: 80,
            terminal_height: 20,
            zen_focus_node_id: None,
            active_overrides: std::collections::HashMap::new(),
            config: LayoutConfig::default(),
        })
        .expect("layout");

    let rect = |id: &str| *out.node_rects.iter().find(|(n, _)| n == id).map(|(_, r)| r).expect("每个节点都要有矩形");
    let (a, z) = (rect("a_tags"), rect("z_plan"));
    assert!(a.width > 0 && z.width > 0, "两块都必须有宽度");
    assert!(a.x + a.width <= z.x || z.x + z.width <= a.x, "矩形不得重叠：a={a:?} z={z:?}");
    assert_eq!(a.width + z.width, 80, "宽度之和必须等于槽宽（不留缝、不越界）");
    assert!(a.x < z.x, "次序按节点 id：a_tags 在左（声明里它是后写的，仍按 id 排）");
}

/// **绑定到不存在的槽位必须被计数**（2026-12-06）：回落行为不变，但"没放对地方"要看得见。
/// 反样本：把 `unbound.push` 删掉 ⇒ 本判据红（那时"放错了"与"放对了"读数相同）。
#[test]
fn a_binding_to_a_missing_slot_is_reported_not_swallowed() {
    let mut s = IntentApplier::snapshot("ready");
    let mut bad = IntentApplier::node("n_bad", NodeType::TextPanel, "x", serde_json::json!({"text":"x"}));
    IntentApplier::set_slot_binding(&mut bad, Some("no_such_slot".into()));
    IntentApplier::push_node(&mut s, bad);

    let manifest = CapabilityManifest {
        agent_name: "t".into(), version: "0".into(), actions: vec![],
        layout_hints: Some(LayoutHints { preferred_panels: vec![], grid: Some(GridDefinition { rows: vec![GridSlot { id: "main".into(), constraint: SlotConstraint::Percentage(100.0), columns: vec![] }] }) }),
    };
    let mut engine = LayoutEngine::new();
    let out = engine.compute(&LayoutRequest {
        snapshot: s, manifest: Some(manifest), terminal_width: 40, terminal_height: 10,
        zen_focus_node_id: None, active_overrides: std::collections::HashMap::new(), config: LayoutConfig::default(),
    }).expect("layout");

    assert_eq!(out.unbound_nodes, vec!["n_bad".to_string()], "绑定落空必须记名");
    assert!(out.node_rects.iter().any(|(n, _)| n == "n_bad"), "但**仍要**回落布局（行为不变）");
}
