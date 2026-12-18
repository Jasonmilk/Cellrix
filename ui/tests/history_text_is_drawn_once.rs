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
        unprojected: &[],
        history: &history,
        buffer: "",
        last_response: None,
        input_active: false,
        scroll: 0, scroll_max: None,
        thinking: "",
        thinking_expanded: false,
        thinking_scroll: 0,
        thinking_max_rows: 6, think_summary_chars: 96,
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

/// **Think 行显示的是推理，不是答案**（2026-12-11 · 附录 R）。
///
/// 反样本：把答案块画进 Think 行（或反之）⇒ 两个标记串位置对调 ⇒ 红。
///
/// **覆盖范围**：只验**第一条** Think 行。前提：一条消息当前**只有一个 Reasoning 块**
/// （`Blocks::push_reasoning` 会把交替到达的增量并成一段）。若将来允许多段，扩展为逐段验。
#[test]
fn the_think_row_carries_reasoning_and_not_the_answer() {
    let node = IntentApplier::node("history", NodeType::TextPanel, "对话", serde_json::json!({"history": true}));
    let mut e = ChatEntry::new(ChatWho::Helix, "12:00", "ANSWER-MARKER");
    e.push_reasoning("REASON-MARKER");
    let history = vec![e];
    let chat = ChatUiState {
        unprojected: &[],
        history: &history, buffer: "", last_response: None, input_active: false, scroll: 0, scroll_max: None,
        thinking: "", thinking_expanded: false, thinking_scroll: 0, thinking_max_rows: 6, think_summary_chars: 96,
        input_only: false, fold_completed_turns: true,
    };
    let backend = ratatui::backend::TestBackend::new(100, 20);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let focus = cellrix_layout::FocusManager::default();
    let theme = cellrix_ui::Theme::default();
    let snap = IntentApplier::snapshot("ready");
    let mut engine = cellrix_layout::LayoutEngine::new();
    let layout = engine.compute(&cellrix_layout::LayoutRequest {
        snapshot: snap.clone(), manifest: None, terminal_width: 100, terminal_height: 20,
        zen_focus_node_id: None, active_overrides: Default::default(),
        config: cellrix_layout::LayoutConfig::default(),
    }).expect("layout");
    let ctx = WidgetContext { theme: &theme, snapshot: &snap, layout: &layout, is_zen: false,
        focus_manager: &focus, chat: Some(&chat) };
    terminal.draw(|f| {
        let w = InputBoxWidget::new(&node, &ctx, &chat);
        f.render_widget(w, ratatui::layout::Rect::new(0, 0, 100, 20));
    }).unwrap();
    let text: String = terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect();
    // 缓冲区是**逐格**拼接的（没有换行符）⇒ 按宽度切片成行
    let chars: Vec<char> = text.chars().collect();
    let rows: Vec<String> = chars.chunks(100).map(|c| c.iter().collect()).collect();
    let think_row = rows.iter().find(|l| l.contains("Think")).expect("必须有 Think 行").clone();
    assert!(think_row.contains("REASON-MARKER"), "Think 行必须是推理：{think_row}");
    assert!(!think_row.contains("ANSWER-MARKER"), "Think 行不得混入答案：{think_row}");
    assert!(text.contains("ANSWER-MARKER"), "答案仍要显示");
}
