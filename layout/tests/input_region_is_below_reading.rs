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

/// **阅读区必须占主体宽度**（2026-12-10 · 附录 N.4 第 3 条）。
///
/// 判据用**可配置下限**（`LayoutLimits.conversation_min_pct`，默认 70），不写死数字。
/// 反样本：把 conversation 压到 30% ⇒ 必须红。
#[test]
fn the_reading_region_keeps_the_majority_of_the_width() {
    // 下限来自**配置**（默认 70）；本测试不依赖 ui crate，故从环境读同一变量、缺省 70。
    let limit: u16 = std::env::var("CELLRIX_CONV_MIN_PCT").ok().and_then(|v| v.parse().ok()).unwrap_or(70);

    let r = rects(manifest(false));
    let conv = r.get("conversation").expect("conversation");
    let pct = (conv.2 as u32 * 100 / 100) as u16; // 总宽 100 列 ⇒ 宽度即百分比
    assert!(pct >= limit, "阅读区宽度 {pct}% < 下限 {limit}%");

    // 反样本：把 conversation 压到 30%
    let mut squeezed = manifest(false);
    if let Some(h) = squeezed.layout_hints.as_mut() {
        if let Some(g) = h.grid.as_mut() {
            if let Some(mid) = g.rows.iter_mut().find(|r| r.id == "middle") {
                for c in mid.columns.iter_mut() {
                    if c.id == "conversation" {
                        c.constraint = SlotConstraint::Percentage(30.0);
                    }
                }
            }
        }
    }
    let r2 = rects(squeezed);
    let conv2 = r2.get("conversation").unwrap();
    let pct2 = conv2.2 as u16;
    assert!(pct2 < limit, "压到 30% 后必须不达标（否则判据恒真）：{pct2}%");
}
