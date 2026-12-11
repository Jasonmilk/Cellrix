//! **输入区在阅读区下方**（2026-12-10 · 附录 N.4 第 2 条 · 接到真 grid）。
//!
//! 用与生产一致的三行 grid（`middle{sidebar,conversation}` / `trajectory` / `chat`），
//! 断言 `chat` 槽位在 `conversation` 下方。反样本：把 `chat` 移到最上行 ⇒ 必红。

use cellrix_layout::input_is_below;
use cellrix_layout::{LayoutConfig, LayoutEngine, LayoutRequest};
use cellrix_protocol::{GridDefinition, GridSlot, LayoutHints, SlotConstraint};
use cellrix_protocol::{CapabilityManifest, IntentApplier, NodeType, SemanticSnapshot};

fn slot(id: &str, c: SlotConstraint, columns: Vec<GridSlot>) -> GridSlot {
    GridSlot { id: id.into(), constraint: c, columns }
}

fn manifest(chat_first: bool) -> CapabilityManifest {
    let middle = slot(
        "middle",
        SlotConstraint::Percentage(70.0),
        vec![
            slot("sidebar", SlotConstraint::Percentage(25.0), vec![]),
            slot("conversation", SlotConstraint::Percentage(75.0), vec![]),
        ],
    );
    let chat = slot("chat", SlotConstraint::Percentage(15.0), vec![]);
    let rows = if chat_first {
        vec![chat.clone(), middle, slot("trajectory", SlotConstraint::Percentage(15.0), vec![])]
    } else {
        vec![middle, slot("trajectory", SlotConstraint::Percentage(15.0), vec![]), chat]
    };
    CapabilityManifest {
        agent_name: "t".into(),
        version: "1".into(),
        actions: vec![],
        layout_hints: Some(LayoutHints { preferred_panels: vec![], grid: Some(GridDefinition { rows }) }),
    }
}

fn rects(m: CapabilityManifest) -> std::collections::HashMap<String, (u16, u16, u16, u16)> {
    let snap: SemanticSnapshot = IntentApplier::snapshot("ready");
    let _ = NodeType::TextPanel;
    let mut e = LayoutEngine::new();
    let out = e
        .compute(&LayoutRequest {
            snapshot: snap,
            manifest: Some(m),
            terminal_width: 100,
            terminal_height: 30,
            zen_focus_node_id: None,
            active_overrides: Default::default(),
            config: LayoutConfig::default(),
        })
        .expect("layout");
    out.slot_rects
        .into_iter()
        .map(|(id, r)| (id, (r.x, r.y, r.width, r.height)))
        .collect()
}

#[test]
fn the_chat_slot_sits_below_the_conversation_slot() {
    let r = rects(manifest(false));
    let conv = r.get("conversation").expect("conversation 槽位必须存在");
    let chat = r.get("chat").expect("chat 槽位必须存在");
    assert!(input_is_below(conv, chat), "输入区必须在阅读区下方：conversation={conv:?} chat={chat:?}");

    let r2 = rects(manifest(true));
    let conv2 = r2.get("conversation").unwrap();
    let chat2 = r2.get("chat").unwrap();
    assert!(!input_is_below(conv2, chat2), "把 chat 移到上行 ⇒ 判据必须红（否则恒真）");
}
