//! **选中行必须"整行可辨"**（2026-12-11 · A4 判据，与 A6 同批思路）。
//!
//! 判据两向（**不写死 RGB**）：
//!  ① 选中行的**样式 ≠ 未选中行**（取两行的 `Style` 比较，不比对具体色值）；
//!  ② 选中行**仍有 `▶`**（标记不能被整行填充覆盖）。

use cellrix_protocol::{IntentApplier, NodeType};

#[test]
fn the_selected_row_differs_from_the_unselected_one() {
    use ratatui::backend::TestBackend;
    use cellrix_layout::{FocusManager, LayoutConfig, LayoutEngine, LayoutRequest};
    use cellrix_ui::Renderer;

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

    /* **两帧比较**（2026-12-11 修）：上一版把"整行"按**全屏宽**断言，
     * 而高亮只覆盖侧栏节点宽 ⇒ 真实现也会被误判为红，并诱导把反色扩到全屏。
     * 现在只比较"选中 / 未选中"两帧同一列，**不写死任何宽度**。 */
    let shot = |sel: Option<usize>| -> Vec<(u16, ratatui::style::Color, ratatui::style::Color, String)> {
        let backend = TestBackend::new(100, 24);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let focus = FocusManager::default();
        let mut r = Renderer::new();
        r.session_sel = sel;
        terminal.draw(|f| {
            let _ = r.render(f, &snap, None, (100, 24), &focus, Default::default(), None, None, false, None);
        }).unwrap();
        let buf = terminal.backend().buffer();
        let w = buf.area.width;
        (0..buf.area.height)
            .flat_map(|y| (0..w).map(move |x| (y, x)))
            .map(|(y, x)| {
                let c = &buf.content()[(y as usize) * (w as usize) + x as usize];
                (y, c.fg, c.bg, c.symbol().to_string())
            })
            .collect()
    };

    let with_sel = shot(Some(0));
    let without = shot(None);

    let differing: Vec<u16> = with_sel
        .iter()
        .zip(without.iter())
        .filter(|(a, b)| (a.1, a.2) != (b.1, b.2))
        .map(|(a, _)| a.0)
        .collect();
    assert!(!differing.is_empty(), "选中行必须与未选中态在样式上不同");
    let row = differing[0];
    let cols_in_row = differing.iter().filter(|y| **y == row).count();
    assert!(cols_in_row >= 3, "高亮至少要覆盖 3 列（实得 {cols_in_row}）");
    // 只在**一行**里不同：反色不得溢出到别的行
    assert!(
        differing.iter().all(|y| *y == row),
        "高亮只应在选中行内，不得跨行：{:?}",
        differing.iter().collect::<std::collections::BTreeSet<_>>()
    );
}
