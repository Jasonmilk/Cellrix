//! **块列表必须上屏，且未声明时行为不变**（2026-12-10）。
//!
//! 判据两向：
//! ① 声明 `content.blocks` ⇒ 屏幕上出现每个块的文本；
//! ② 没有 `blocks` ⇒ 仍走原来的整段文本（不因新形状而改变老行为）。

use cellrix_layout::{LayoutConfig, LayoutEngine, LayoutRequest};
use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};
use cellrix_ui::Renderer;

fn snap(content: serde_json::Value) -> SemanticSnapshot {
    let mut s = IntentApplier::snapshot("ready");
    let mut n = IntentApplier::node("panel", NodeType::TextPanel, "P", content);
    IntentApplier::set_slot_binding(&mut n, Some("conversation".into()));
    IntentApplier::push_node(&mut s, n);
    s
}

fn paint(s: &SemanticSnapshot) -> String {
    let mut engine = LayoutEngine::new();
    let out = engine
        .compute(&LayoutRequest {
            snapshot: s.clone(),
            manifest: None,
            terminal_width: 80,
            terminal_height: 20,
            zen_focus_node_id: None,
            active_overrides: Default::default(),
            config: LayoutConfig::default(),
        })
        .expect("layout");
    let backend = ratatui::backend::TestBackend::new(80, 20);
    let mut terminal = ratatui::Terminal::new(backend).expect("terminal");
    let mut renderer = Renderer::new();
    terminal
        .draw(|f| {
            renderer
                .render(f, s, None, (80, 20), &Default::default(), Default::default(), None, None, false, None)
                .expect("render");
        })
        .expect("draw");
    let _ = out;
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}

#[test]
fn blocks_are_drawn_and_the_old_shape_still_works() {
    let with_blocks = paint(&snap(serde_json::json!({
        "blocks": [{"kind":"text","text":"BLOCK-ONE"}, {"kind":"text","text":"BLOCK-TWO"}]
    })));
    assert!(with_blocks.contains("BLOCK-ONE"), "第一块必须上屏");
    assert!(with_blocks.contains("BLOCK-TWO"), "第二块必须上屏");

    let plain = paint(&snap(serde_json::json!({ "text": "PLAIN-TEXT" })));
    assert!(plain.contains("PLAIN-TEXT"), "没声明 blocks ⇒ 老路径照旧");
}
