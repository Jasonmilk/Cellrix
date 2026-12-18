//! **折叠态思考摘要的字符上限来自配置**（2026-12-11）。
//!
//! `CELLRIX_THINK_SUMMARY_CHARS` 过去只被解析、夹紧，**没有消费点**：折叠摘要的截断用的是
//! 隐式的 `宽度 − 12`。现在 `cap = min(宽度 − 12, 配置值)`：宽度决定"放得下多少"，
//! 配置决定"最多信多少"。
//!
//! 为什么在 widget 层测：**只有"已完成的轮"才走折叠态**（`completed_turn`），
//! 而"当前这一轮"走展开态（行数由 `process_max_rows` 管）。进程级造"两轮"要把
//! driver/helix 的交替也造出来，反而把判据绑在别的机制上。这里直接把两轮喂给控件。
//!
//! 判据两向：上限 8 ⇒ 摘要 ≤8 字且带省略号；上限 96 ⇒ 同一句话完整显示。
//! 另加一条结构判据：app 必须把 `limits.think_summary_chars` 传进 `ChatUiState`
//! （否则"配置接了却没接到控件"仍然是谎）。

use cellrix_protocol::{IntentApplier, NodeType};
use cellrix_ui::app::state::{ChatEntry, ChatWho};
use cellrix_ui::blocks::Blocks;
use cellrix_ui::widgets::{ChatUiState, InputBoxWidget, WidgetContext};

fn render_with_cap(summary_chars: u16) -> String {
    let node = IntentApplier::node(
        "history",
        NodeType::TextPanel,
        "对话",
        serde_json::json!({ "history": true }),
    );
    /* 两轮：第一轮是**已完成的轮**（会被折叠），第二轮是最新轮。 */
    let mut first = ChatEntry::new(ChatWho::Helix, "12:00", "");
    first.blocks = {
        let mut b = Blocks::default();
        b.push_reasoning("SUMMARY_ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        b.push_text("答一");
        b
    };
    let history = vec![
        first,
        ChatEntry::new(ChatWho::Driver, "12:01", "再问一句"),
        ChatEntry::new(ChatWho::Helix, "12:02", "答二"),
    ];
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
        thinking_max_rows: 6,
        think_summary_chars: summary_chars,
        input_only: false,
        fold_completed_turns: true,
    };
    let backend = ratatui::backend::TestBackend::new(120, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    let focus = cellrix_layout::FocusManager::default();
    let theme = cellrix_ui::Theme::default();
    let snap = IntentApplier::snapshot("ready");
    let mut engine = cellrix_layout::LayoutEngine::new();
    let layout = engine
        .compute(&cellrix_layout::LayoutRequest {
            snapshot: snap.clone(),
            manifest: None,
            terminal_width: 120,
            terminal_height: 30,
            zen_focus_node_id: None,
            active_overrides: Default::default(),
            config: cellrix_layout::LayoutConfig::default(),
        })
        .unwrap();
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
            f.render_widget(w, ratatui::layout::Rect::new(0, 0, 120, 30));
        })
        .unwrap();
    terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect()
}

#[test]
fn a_small_cap_truncates_the_folded_summary_and_names_it() {
    let screen = render_with_cap(8);
    assert!(
        screen.contains("SUMMARY_"),
        "摘要仍要能看出是哪段思考：\n{screen}"
    );
    assert!(screen.contains('…'), "超过上限必须加省略号（不静默截断）：\n{screen}");
    assert!(
        !screen.contains("SUMMARY_ABCD"),
        "上限 8 ⇒ 不得出现超过 8 字：\n{screen}"
    );
}

#[test]
fn the_default_cap_shows_the_same_line_in_full() {
    let screen = render_with_cap(96);
    assert!(
        screen.contains("SUMMARY_ABCDEFGHIJKLMNOP"),
        "默认上限 96 ⇒ 同一句话必须完整：\n{screen}"
    );
}

/// 结构判据：app 必须把配置**传进**控件（否则"接到了"只到 `App` 为止）。
#[test]
fn the_app_hands_the_setting_to_the_widget() {
    let app = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs"))
        .expect("read app.rs");
    assert!(
        app.contains("think_summary_chars: self.limits.think_summary_chars"),
        "`App::limits.think_summary_chars` 必须传给 `ChatUiState`"
    );
}
