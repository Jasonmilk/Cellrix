//! **选中行必须"整行可辨"**（2026-12-11 · A4 判据，与 A6 同批思路）。
//!
//! 判据两向（**不写死 RGB**）：
//!  ① 选中行的**样式 ≠ 未选中行**（取两行的 `Style` 比较，不比对具体色值）；
//!  ② 选中行**仍有 `▶`**（标记不能被整行填充覆盖）。

use cellrix_protocol::{IntentApplier, NodeType};

#[test]
fn the_selected_row_differs_from_its_neighbours() {
    use ratatui::backend::TestBackend;
    use cellrix_layout::{FocusManager, LayoutConfig, LayoutEngine, LayoutRequest};
    use cellrix_ui::{Renderer, Theme};

    let mut snap = IntentApplier::snapshot("ready");
    let mut n = IntentApplier::node(
        "sessions",
        NodeType::StateTree,
        "会话",
        serde_json::json!({ "branches": ["run-a 第一段", "run-b 第二段"] }),
    );
    IntentApplier::set_slot_binding(&mut n, Some("sidebar".into()));
    IntentApplier::push_node(&mut snap, n);

    let mut engine = LayoutEngine::new();
    let _ = engine.compute(&LayoutRequest {
        snapshot: snap.clone(), manifest: None, terminal_width: 100, terminal_height: 24,
        zen_focus_node_id: None, active_overrides: Default::default(), config: LayoutConfig::default(),
    }).unwrap();
    let backend = TestBackend::new(100, 24);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let focus = FocusManager::default();
    let mut r = Renderer::new();
    r.session_sel = Some(0);
    terminal.draw(|f| {
        let _ = r.render(f, &snap, None, (100, 24), &focus, Default::default(), None, None, false, None);
    }).unwrap();
    let buf = terminal.backend().buffer();
    let w = buf.area.width as usize;

    // 找含 `▶` 的行，与它的下一行比较**样式**（背景或前景不同即"整行可辨"）
    let mut sel_row = None;
    for y in 0..buf.area.height as usize {
        let row: String = (0..w).map(|x| buf.content()[y * w + x].symbol().to_string()).collect();
        if row.contains('▶') { sel_row = Some(y); break; }
    }
    let y = sel_row.expect("选中行必须带 ▶");
    let other = y + 1;
    let cell_a = &buf.content()[y * w + 2];
    let cell_b = &buf.content()[other * w + 2];
    assert_ne!(
        (cell_a.fg, cell_a.bg),
        (cell_b.fg, cell_b.bg),
        "选中行样式必须与邻行不同（整行可辨），且不依赖具体色值"
    );
    let _ = Theme::default();
}
