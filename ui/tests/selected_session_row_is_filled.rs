//! **选中行必须"整行可辨"，且 `▶` 不被覆盖**（2026-12-11 · A4 判据）。
//!
//! 判据（**两帧比较，不写死宽度**）：
//!  ① 选中帧与未选中帧在**同一列**上样式不同 ⇒ 高亮生效；
//!  ② 差异列数 ≥ **该节点矩形宽度 − 3**（3 是**标注的容差**，不是判据本体）；
//!  ③ 差异**只在选中那一行**（不得溢出到邻行）；
//!  ④ 选中帧里 `▶` **仍然存在**（整行填充不得把它盖掉）。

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
    let out = engine.compute(&LayoutRequest {
        snapshot: snap.clone(), manifest: None, terminal_width: 100, terminal_height: 24,
        zen_focus_node_id: None, active_overrides: Default::default(), config: LayoutConfig::default(),
    }).unwrap();
    let node_w = out
        .node_rects
        .iter()
        .find(|(id, _)| id == "sessions")
        .map(|(_, r)| r.width)
        .expect("sessions 必须有矩形");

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
    let cols_in_row = differing.iter().filter(|y| **y == row).count() as u16;
    /* 3 是**标注容差**（边框/占位格），不是判据本体；判据本体 = 覆盖整个节点宽度。 */
    assert!(
        cols_in_row + 3 >= node_w,
        "高亮必须覆盖整个节点宽度：实得 {cols_in_row} / 节点宽 {node_w}"
    );
    // 只在**一行**里不同：反色不得溢出到别的行
    assert!(
        differing.iter().all(|y| *y == row),
        "高亮只应在选中行内，不得跨行：{:?}",
        differing.iter().collect::<std::collections::BTreeSet<_>>()
    );
    let has_arrow = with_sel
        .iter()
        .filter(|(y, _, _, sym)| *y == row && sym == "▶")
        .count();
    assert!(has_arrow >= 1, "选中帧里 `▶` 必须仍在（整行填充不得覆盖它）");
}
