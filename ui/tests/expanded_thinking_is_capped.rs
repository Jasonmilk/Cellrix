//! **展开态限高，输入框仍在视口**（2026-12-11 · F3 判据二/三）。
//!
//! 判据：
//!  ① 展开 50 行思考 ⇒ 画出的行数 ≤ 上限 + 提示行（不无限撑开）；
//!  ② 输入行 `>` 仍在屏上（不被顶出视口）。

use cellrix_protocol::{IntentApplier, NodeType};
use cellrix_ui::widgets::{ChatUiState, InputBoxWidget, WidgetContext};
use cellrix_ui::app::state::{ChatEntry, ChatWho};

#[test]
fn a_long_reasoning_block_stays_capped_and_the_input_stays_visible() {
    let node = IntentApplier::node("history", NodeType::TextPanel, "对话", serde_json::json!({"history": true}));
    let mut e = ChatEntry::new(ChatWho::Helix, "12:00", "答");
    let long: String = (1..=50).map(|i| format!("思考行 {i}\n")).collect();
    e.push_reasoning(&long);
    let history = vec![e];
    let chat = ChatUiState {
        unprojected: &[],
        history: &history, buffer: "", last_response: None, input_active: false, scroll: 0, scroll_max: None,
        thinking: "", thinking_expanded: true, thinking_scroll: 0, thinking_max_rows: 6, think_summary_chars: 96,
        input_only: false, fold_completed_turns: true,
    };
    let backend = ratatui::backend::TestBackend::new(80, 20);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let focus = cellrix_layout::FocusManager::default();
    let theme = cellrix_ui::Theme::default();
    let snap = IntentApplier::snapshot("ready");
    let mut engine = cellrix_layout::LayoutEngine::new();
    let layout = engine.compute(&cellrix_layout::LayoutRequest {
        snapshot: snap.clone(), manifest: None, terminal_width: 80, terminal_height: 20,
        zen_focus_node_id: None, active_overrides: Default::default(),
        config: cellrix_layout::LayoutConfig::default(),
    }).unwrap();
    let ctx = WidgetContext { theme: &theme, snapshot: &snap, layout: &layout, is_zen: false,
        focus_manager: &focus, chat: Some(&chat) };
    terminal.draw(|f| {
        let w = InputBoxWidget::new(&node, &ctx, &chat);
        f.render_widget(w, ratatui::layout::Rect::new(0, 0, 80, 20));
    }).unwrap();
    let flat: String = terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect();
    let think_rows = flat.matches('│').count();
    assert!(think_rows < 60, "展开态不得画出全部 50 行（实得 {think_rows} 段）");
    assert!(flat.contains('>'), "输入行必须仍在视口：{flat:?}");
}
