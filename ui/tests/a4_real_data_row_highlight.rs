//! **A4 真机数据的离屏判据**（2026-12-11）。
//!
//! 夹具来源：`ui/tests/fixtures/live_sessions.json` —— **真链 `/v1/sessions` 抓下来的真实 period**，
//! 不是编的样本。渲染走真实 widget 路径（`Renderer::render` + 真快照），
//! 断言：① 选中行与未选中态**样式不同**；② 差异**只在一行内**；③ `▶` 仍在。
//!
//! **为什么不从终端 dump 判**：现有 `CELLRIX_DUMP_SCREEN` 只 dump `input_box` 的 area 且只取符号，
//! 既读不到侧栏、也看不出 `bg` ⇒ 用它判"没生效"是量具失真。

use cellrix_protocol::{IntentApplier, NodeType};

fn sessions_from_real_data() -> serde_json::Value {
    let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/live_sessions.json"))
        .expect("真链夹具缺失：先抓 /v1/sessions");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&raw).expect("夹具必须是 JSON 数组");
    let branches: Vec<String> = rows
        .iter()
        .map(|r| {
            let id = r["period_id"].as_str().unwrap_or("");
            let pv = r["preview"].as_str().unwrap_or("");
            format!("{} {}", &id[..id.len().min(17)], pv)
        })
        .collect();
    assert!(branches.len() >= 2, "真链夹具至少两条会话，否则判据无意义");
    serde_json::json!({ "branches": branches })
}

#[test]
fn the_selected_session_row_is_filled_on_real_data() {
    use ratatui::backend::TestBackend;
    use cellrix_layout::{FocusManager, LayoutConfig, LayoutEngine, LayoutRequest};
    use cellrix_ui::Renderer;

    let mut snap = IntentApplier::snapshot("ready");
    let mut n = IntentApplier::node("sessions", NodeType::StateTree, "会话", sessions_from_real_data());
    IntentApplier::set_slot_binding(&mut n, Some("sidebar".into()));
    IntentApplier::push_node(&mut snap, n);

    let mut engine = LayoutEngine::new();
    let out = engine
        .compute(&LayoutRequest {
            snapshot: snap.clone(), manifest: None, terminal_width: 100, terminal_height: 24,
            zen_focus_node_id: None, active_overrides: Default::default(),
            config: LayoutConfig::default(),
        })
        .unwrap();
    let node_w = out
        .node_rects
        .iter()
        .find(|(id, _)| id == "sessions")
        .map(|(_, r)| r.width)
        .expect("sessions 必须有矩形");

    let shot = |sel: Option<usize>| {
        let backend = TestBackend::new(100, 24);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let focus = FocusManager::default();
        let mut r = Renderer::new();
        r.session_sel = sel;
        terminal
            .draw(|f| {
                let _ = r.render(f, &snap, None, (100, 24), &focus, Default::default(), None, None, false, None);
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        let w = buf.area.width as usize;
        (0..buf.area.height as usize)
            .flat_map(|y| (0..w).map(move |x| (y, x)))
            .map(|(y, x)| {
                let c = &buf.content()[y * w + x];
                (y as u16, x as u16, c.fg, c.bg, c.symbol().to_string())
            })
            .collect::<Vec<_>>()
    };

    let with_sel = shot(Some(0));
    let without = shot(None);

    /* **只比较"真被画过的格"**（2026-12-11 修）：宽字符的后半格是占位空格、样式恒为 `Reset`，
     * 它在**两帧里都一样**，却会把"整行覆盖"误算成漏格（实测漏 11 格，全是奇数列）。
     * 判据因此限定为：**该行里非 Reset 的格，必须每一格样式都不同**。 */
    let painted: Vec<(u16, u16)> = without
        .iter()
        .filter(|c| !(c.2 == ratatui::style::Color::Reset && c.3 == ratatui::style::Color::Reset))
        .map(|c| (c.0, c.1))
        .collect();
    let row = with_sel
        .iter()
        .find(|c| c.4 == "▶")
        .map(|c| c.0)
        .expect("选中帧必须有 ▶");
    let row_cells: Vec<&(u16, u16, ratatui::style::Color, ratatui::style::Color, String)> =
        with_sel.iter().filter(|c| c.0 == row).collect();
    let row_without: Vec<&(u16, u16, ratatui::style::Color, ratatui::style::Color, String)> =
        without.iter().filter(|c| c.0 == row).collect(  );

    let mut checked = 0;
    let mut differing = 0;
    for (a, b) in row_cells.iter().zip(row_without.iter()) {
        if !painted.contains(&(row, a.1)) {
            continue; // 占位格不参与
        }
        checked += 1;
        if (a.2, a.3) != (b.2, b.3) {
            differing += 1;
        }
    }
    /* `/2` 的依据：宽字符使**一半的格是占位**（不参与比较），
     * 所以"真被画过的格"数量上限约等于 `node_w/2`；低于此值说明截图或布局异常，判据不可信。 */
    assert!(checked >= node_w as usize / 2, "该行被画的格太少（{checked}），判据不可信");
    assert_eq!(
        differing, checked,
        "选中行的**每一格**都必须与未选中态不同（实得 {differing}/{checked}）"
    );
    // 高亮不得跨行：别的行不应出现同样的整行变化
    let other_rows_changed = with_sel
        .iter()
        .zip(without.iter())
        .any(|(a, b)| a.0 != row && (a.2, a.3) != (b.2, b.3));
    assert!(!other_rows_changed, "高亮不得溢出到其它行");
}
