//! **同一段正文只画一次**（2026-12-11）。
//!
//! 由来：真机截图里同一段回答出现两遍、字符互相覆盖。用**离屏渲染**判定：
//! 同一状态画出来，正文标记串在屏幕里只能出现一次。
//!
//! 反样本：若渲染路径重复（例如先按文本、再按块各画一遍）⇒ 出现两次 ⇒ 红。

use cellrix_protocol::{IntentApplier, NodeType};
use cellrix_ui::app::state::{ChatEntry, ChatWho};
use cellrix_ui::widgets::{ChatUiState, InputBoxWidget, WidgetContext};

#[test]
fn the_answer_text_appears_once_on_screen() {
    let node = IntentApplier::node("history", NodeType::TextPanel, "对话", serde_json::json!({"history": true}));
    let mut e = ChatEntry::new(ChatWho::Helix, "12:00", "MARKER-ONE 这是回答正文");
    e.push_reasoning("先想一会儿");
    let history = vec![e];

    let chat = ChatUiState {
        history: &history,
        buffer: "",
        last_response: None,
        input_active: false,
        scroll: 0,
        thinking: "",
        thinking_expanded: false,
        thinking_scroll: 0,
        thinking_max_rows: 6,
        input_only: false,
        fold_completed_turns: true,
    };

    let backend = ratatui::backend::TestBackend::new(80, 20);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let focus = cellrix_layout::FocusManager::default();
    let theme = cellrix_ui::Theme::default();
    let snap = IntentApplier::snapshot("ready");
    let mut engine = cellrix_layout::LayoutEngine::new();
    let layout = engine
        .compute(&cellrix_layout::LayoutRequest {
            snapshot: snap.clone(),
            manifest: None,
            terminal_width: 80,
            terminal_height: 20,
            zen_focus_node_id: None,
            active_overrides: Default::default(),
            config: cellrix_layout::LayoutConfig::default(),
        })
        .expect("layout");
    let ctx = WidgetContext {
        theme: &theme,
        snapshot: &snap,
        layout: &layout,
        is_zen: false,
        focus_manager: &focus,
        chat: Some(&chat),
    };
    terminal
        .draw(|f| {
            let w = InputBoxWidget::new(&node, &ctx, &chat);
            f.render_widget(w, ratatui::layout::Rect::new(0, 0, 80, 20));
        })
        .unwrap();
    let text: String = terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect();
    let n = text.matches("MARKER-ONE").count();
    assert_eq!(n, 1, "正文只应画一次（实得 {n} 次）");
}
