//! **思考区行数上限是"部件规则"**（2026-12-15 · 批 1 只加判据 · 补具名缺口）。
//!
//! 由来：`process_max_rows` 的旧判据走 App 级路径（喂事件 ⇒ App 状态 ⇒ 屏上数行）；
//! 封后门后 App 不再从本地镜像绘制思考（`[thinking:unprojected]`），该路径**不可达**
//! ⇒ 上限规则仍在，但判据没了落点。这里把它钉在**部件层**：给定带 Reasoning 块的**活跃轮**
//! （`fold_completed_turns` 下非完成轮才走展开态窗口），`thinking_max_rows` 决定画几行。
//!
//! 判据两向：
//!  ① max_rows=2 ⇒ 只画 2 行思考，且**说出还有多少行**（`… 5 行`），不静默截断；
//!  ② max_rows=6 ⇒ 画得更多（证明是上限在起作用，不是恒定值）。
/// Mutation: 把 `let h = self.chat.thinking_max_rows.max(1);` 改成 `let h = 99;` ⇒ ① 红（画满 5 行且无提示行）。

use cellrix_protocol::{IntentApplier, NodeType};
use cellrix_ui::app::state::{ChatEntry, ChatWho};
use cellrix_ui::widgets::{ChatUiState, InputBoxWidget, WidgetContext};

fn render(max_rows: u16) -> String {
    let node = IntentApplier::node("history", NodeType::TextPanel, "对话", serde_json::json!({"history": true}));
    let mut e = ChatEntry::new(ChatWho::Helix, "12:00", "答");
    e.push_reasoning("THINK_A\nTHINK_B\nTHINK_C\nTHINK_D\nTHINK_E\n");
    let history = vec![e];
    let chat = ChatUiState {
        unprojected: &[],
        history: &history, buffer: "", last_response: None, input_active: false, scroll: 0, scroll_max: None,
        thinking: "", thinking_expanded: true, thinking_scroll: 0, thinking_max_rows: max_rows, think_summary_chars: 96,
        input_only: false, fold_completed_turns: true,
    };
    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let focus = cellrix_layout::FocusManager::default();
    let theme = cellrix_ui::Theme::default();
    let snap = IntentApplier::snapshot("ready");
    let mut engine = cellrix_layout::LayoutEngine::new();
    let layout = engine.compute(&cellrix_layout::LayoutRequest {
        snapshot: snap.clone(), manifest: None, terminal_width: 100, terminal_height: 30,
        zen_focus_node_id: None, active_overrides: Default::default(),
        config: cellrix_layout::LayoutConfig::default(),
    }).unwrap();
    let ctx = WidgetContext { theme: &theme, snapshot: &snap, layout: &layout, is_zen: false,
        focus_manager: &focus, chat: Some(&chat) };
    terminal.draw(|f| {
        let w = InputBoxWidget::new(&node, &ctx, &chat);
        f.render_widget(w, ratatui::layout::Rect::new(0, 0, 100, 30));
    }).unwrap();
    terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect()
}

#[test]
fn the_cap_hides_rows_and_says_how_many_were_hidden() {
    let two = render(2);
    let shown_two = ["THINK_A", "THINK_B", "THINK_C", "THINK_D", "THINK_E"].iter().filter(|m| two.contains(**m)).count();
    assert_eq!(shown_two, 2, "max_rows=2 ⇒ 只该画前 2 行：{two}");
    assert!(two.contains("5 行"), "超出上限必须说出「…5 行」（不静默截断）：{two}");

    let six = render(6);
    let shown_six = ["THINK_A", "THINK_B", "THINK_C", "THINK_D", "THINK_E"].iter().filter(|m| six.contains(**m)).count();
    assert!(shown_six > shown_two, "上限放大必须真的多画（否则本判据没测到差别）：{shown_six} vs {shown_two}");
}
