//! **追加一块 ⇒ 只画新增那一块**（2026-12-10）。
//!
//! 反样本（必须红）：把 `first_changed_block` 恒返回 0 ⇒ 每次都全画 ⇒ 计数等于总块数。
//! 另一向：**改第一块 ⇒ 必须全部重画**（否则"只画尾巴"会把改动丢掉）。

use cellrix_layout::{LayoutConfig, LayoutEngine, LayoutRequest};
use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};
use cellrix_ui::Renderer;

fn snap(blocks: &[&str]) -> SemanticSnapshot {
    let mut s = IntentApplier::snapshot("ready");
    let content = serde_json::json!({ "blocks": blocks.iter().map(|b| serde_json::json!({"kind":"text","text":b})).collect::<Vec<_>>() });
    let mut n = IntentApplier::node("panel", NodeType::TextPanel, "P", content);
    IntentApplier::set_slot_binding(&mut n, Some("conversation".into()));
    IntentApplier::push_node(&mut s, n);
    s
}

fn draw(r: &mut Renderer, s: &SemanticSnapshot) -> (String, u64) {
    let mut engine = LayoutEngine::new();
    let _ = engine.compute(&LayoutRequest {
        snapshot: s.clone(), manifest: None, terminal_width: 80, terminal_height: 20,
        zen_focus_node_id: None, active_overrides: Default::default(), config: LayoutConfig::default(),
    }).expect("layout");
    let backend = ratatui::backend::TestBackend::new(80, 20);
    let mut terminal = ratatui::Terminal::new(backend).expect("t");
    terminal.draw(|f| {
        r.render(f, s, None, (80, 20), &Default::default(), Default::default(), None, None, false, None).expect("render");
    }).expect("draw");
    let text: String = terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect();
    (text, r.blocks_repainted)
}

#[test]
fn appending_a_block_repaints_one_and_changing_the_first_repaints_all() {
    let mut r = Renderer::new();
    let _ = draw(&mut r, &snap(&["A", "B"]));
    let before = r.blocks_repainted;

    let (text, after) = draw(&mut r, &snap(&["A", "B", "C"]));
    assert!(text.contains('C'), "新增块必须上屏");
    assert_eq!(after - before, 1, "追加一块 ⇒ 只重画 1 块（实得 {}）", after - before);

    let before2 = r.blocks_repainted;
    let (text2, after2) = draw(&mut r, &snap(&["Z", "B", "C"]));
    assert!(text2.contains('Z'), "改掉的块必须上屏");
    assert_eq!(after2 - before2, 3, "改第一块 ⇒ 三块全部重画（实得 {}）", after2 - before2);
}
