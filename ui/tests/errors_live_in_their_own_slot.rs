//! **失败不占助手正文槽**（2026-12-11 · F5）。
//!
//! 判据两向：错误行渲染后**不得**带 `Helix` 抬头；普通回答**必须**带。

use cellrix_protocol::{IntentApplier, NodeType};
use cellrix_ui::app::state::{ChatEntry, ChatWho};
use cellrix_ui::widgets::{ChatUiState, InputBoxWidget, WidgetContext};

fn render(entry: ChatEntry) -> String {
    let node = IntentApplier::node("history", NodeType::TextPanel, "对话", serde_json::json!({"history": true}));
    let history = vec![entry];
    let chat = ChatUiState {
        unprojected: &[],
        history: &history, buffer: "", last_response: None, input_active: false, scroll: 0, scroll_max: None,
        thinking: "", thinking_expanded: false, thinking_scroll: 0, thinking_max_rows: 6, think_summary_chars: 96,
        input_only: false, fold_completed_turns: true,
    };
    let backend = ratatui::backend::TestBackend::new(100, 12);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let focus = cellrix_layout::FocusManager::default();
    let theme = cellrix_ui::Theme::default();
    let snap = IntentApplier::snapshot("ready");
    let mut engine = cellrix_layout::LayoutEngine::new();
    let layout = engine.compute(&cellrix_layout::LayoutRequest {
        snapshot: snap.clone(), manifest: None, terminal_width: 100, terminal_height: 12,
        zen_focus_node_id: None, active_overrides: Default::default(),
        config: cellrix_layout::LayoutConfig::default(),
    }).unwrap();
    let ctx = WidgetContext { theme: &theme, snapshot: &snap, layout: &layout, is_zen: false,
        focus_manager: &focus, chat: Some(&chat) };
    terminal.draw(|f| {
        let w = InputBoxWidget::new(&node, &ctx, &chat);
        f.render_widget(w, ratatui::layout::Rect::new(0, 0, 100, 12));
    }).unwrap();
    terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect()
}

#[test]
fn a_failure_is_not_dressed_as_an_assistant_turn() {
    let err = render(ChatEntry::new(ChatWho::Helix, "12:00", "✗ 调用模型失败：超时"));
    /* 宽字符在缓冲区里占两格（第二格是占位）⇒ 断言前先去掉空白。 */
    let flat = err.replace(' ', "");
    assert!(flat.contains("调用模型失败"), "错误内容必须仍在");
    assert!(!err.contains("Helix"), "错误不得带助手抬头：{err}");

    let ok = render(ChatEntry::new(ChatWho::Helix, "12:00", "正常回答"));
    assert!(ok.contains("Helix"), "普通回答仍必须带抬头");
}
