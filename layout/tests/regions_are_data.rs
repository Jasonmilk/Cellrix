//! **S6 / M-2：区域是数据，不是代码**（`docs/PLAN-interactive-surface.md` §3 S6）。
//!
//! 先取读数再动手：协议里**早就有**显式网格契约——
//! `LayoutHints.grid: Option<GridDefinition>`（`protocol/src/manifest.rs:38-60`），
//! `GridSlot { id, constraint: Percentage|FixedLines|Min }`；布局引擎也**早就有**显式路径
//! `LayoutSpec::Explicit(grid)` + `build_slots_from_grid`（`layout/src/layout_engine.rs:258`）。
//!
//! ⇒ 所以「五区」不需要发明新契约：**加一个区域 = 往数据里加一个 `GridSlot`**。
//! 反样本：同样的代码只声明 4 个 ⇒ 必须只得到 4 个（证明读的是数据，不是常量）。
//!
//! 具名局限：只证**布局层**由数据决定；**让 agent 真发这份数据**属 M-2 另一半（改 manifest 产出方 ⇒ ②）。

use cellrix_layout::{LayoutEngine, LayoutRequest};
use cellrix_layout::LayoutConfig;
use cellrix_protocol::SlotConstraint;
use cellrix_protocol::{CapabilityManifest, GridDefinition, GridSlot, LayoutHints, SemanticSnapshot};

fn slots_for(rows: Vec<(&str, SlotConstraint)>) -> Vec<(String, cellrix_layout::LayoutRect)> {
    let mut engine = LayoutEngine::new();
    let hints = LayoutHints {
        preferred_panels: vec![],
        grid: Some(GridDefinition {
            rows: rows
                .into_iter()
                .map(|(id, constraint)| GridSlot { id: id.to_string(), constraint })
                .collect(),
        }),
    };
    let manifest = CapabilityManifest {
        agent_name: "grid-probe".into(),
        version: "0".into(),
        actions: vec![],
        layout_hints: Some(hints),
    };
    let req = LayoutRequest {
        snapshot: SemanticSnapshot::new(0, "ok".into()),
        manifest: Some(manifest),
        terminal_width: 100,
        terminal_height: 40,
        zen_focus_node_id: None,
        active_overrides: Default::default(),
        config: LayoutConfig::default(),
    };
    engine
        .compute(&req)
        .expect("显式网格必须能算出布局")
        .slot_rects
}

#[test]
fn five_regions_come_from_data_and_the_engine_is_untouched() {
    let five = slots_for(vec![
        ("sidebar", SlotConstraint::Percentage(25.0)),
        ("conversation", SlotConstraint::Percentage(50.0)),
        ("trajectory", SlotConstraint::Percentage(25.0)),
        ("chat", SlotConstraint::FixedLines(9)),
        ("status", SlotConstraint::FixedLines(1)),
    ]);
    let ids: Vec<&str> = five.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids.len(), 5, "声明 5 个区域就应得到 5 个槽位（引擎未改一行）：{ids:?}");
    for want in ["sidebar", "conversation", "trajectory", "chat", "status"] {
        assert!(ids.contains(&want), "缺失声明过的区域 {want}：{ids:?}");
    }
    let chat = five.iter().find(|(id, _)| id == "chat").unwrap().1;
    let status = five.iter().find(|(id, _)| id == "status").unwrap().1;
    assert_eq!(chat.height, 9, "chat 声明 FixedLines(9)");
    assert_eq!(status.height, 1, "status 声明 FixedLines(1)");

    let four = slots_for(vec![
        ("sidebar", SlotConstraint::Percentage(25.0)),
        ("conversation", SlotConstraint::Percentage(75.0)),
        ("chat", SlotConstraint::FixedLines(9)),
        ("status", SlotConstraint::FixedLines(1)),
    ]);
    assert_eq!(four.len(), 4, "区域数量必须跟着数据走，而不是跟着常量走");
}
