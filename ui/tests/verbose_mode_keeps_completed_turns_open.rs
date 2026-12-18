//! **档位 4（`policy_for`）两向可判**（2026-12-13）。
//!
//! `fold_completed_turns` 决定"已完成的轮"要不要把过程块折成 1 行：
//! `compact/standard/detailed` ⇒ **折叠**；`verbose` ⇒ **不折叠**（过程块照展开）。
//!
//! 这条策略过去只被 TUI 读、**没有判据**：谁把 `verbose` 的值抄错一行，
//! 用户看到的是"切换档位没变化"——正是本卷反复的"切换了但读数不变"。
//!
//! 判据两向：
//!   ① 纯函数：四个档位各自的 `fold_completed_turns` 必须精确（三真一假）；
//!   ② 绘制：同一份两条消息的记录，`fold_completed_turns=false` 时**已完成的轮**占的行数
//!      必须**多于** `true` 时（不是"看起来不同"，是行数不等）。

use cellrix_protocol::{IntentApplier, NodeType};
use cellrix_ui::app::state::{ChatEntry, ChatWho};
use cellrix_ui::blocks::Blocks;
use cellrix_ui::presentation::{policy_for, ViewMode};
use cellrix_ui::widgets::{ChatUiState, InputBoxWidget, WidgetContext};

/// 纯函数两向：三档折叠、`verbose` 不折叠。
#[test]
fn only_verbose_keeps_completed_turns_unfolded() {
    assert!(policy_for(ViewMode::Compact).fold_completed_turns);
    assert!(policy_for(ViewMode::Standard).fold_completed_turns);
    assert!(policy_for(ViewMode::Detailed).fold_completed_turns);
    assert!(
        !policy_for(ViewMode::Verbose).fold_completed_turns,
        "verbose 必须保持过程块展开"
    );
}

/// 绘制两向：同一份记录，折叠开关只该影响**已完成轮**的行数。
fn rows_with_fold(fold: bool, expanded: bool) -> usize {
    let node = IntentApplier::node(
        "history",
        NodeType::TextPanel,
        "对话",
        serde_json::json!({ "history": true }),
    );
    let make = |turn: &str| {
        let mut e = ChatEntry::new(ChatWho::Helix, "12:00", "");
        e.blocks = {
            let mut b = Blocks::default();
            b.push_reasoning(&format!("{turn} 的思考第一行\n第二行\n第三行"));
            b.push_text(&format!("{turn} 的正文"));
            b
        };
        e
    };
    /* 两轮：第一条是**已完成的轮**（会被折叠规则看到），第二条是最新轮。 */
    let history = vec![
        make("旧轮"),
        ChatEntry::new(ChatWho::Driver, "12:01", "再问"),
        make("新轮"),
    ];
    let chat = ChatUiState {
        unprojected: &[],
        history: &history,
        buffer: "",
        last_response: None,
        input_active: false,
        scroll: 0, scroll_max: None,
        thinking: "",
        thinking_expanded: expanded,
        thinking_scroll: 0,
        thinking_max_rows: 6,
        think_summary_chars: 96,
        input_only: false,
        fold_completed_turns: fold,
    };
    let backend = ratatui::backend::TestBackend::new(120, 40);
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
            terminal_height: 40,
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
            f.render_widget(w, ratatui::layout::Rect::new(0, 0, 120, 40));
        })
        .unwrap();
    /* **只数面板内部**的行：左右边框（`│`）会让每一行都"非空"，
     * 所以按列取中间那段（`1..119`）再看有没有字（2026-12-13 实测：按整行数恒等）。 */
    let cells = terminal.backend().buffer().content().to_vec();
    cells
        .chunks(120)
        .filter(|row| {
            let inner = row.get(1..119).unwrap_or(&[]);
            inner.iter().any(|c| c.symbol().trim() != "")
        })
        .count()
}

/// 绘制两向（**真实语义**，2026-12-13 实测）：
/// `fold_completed_turns` 只在**思考展开态**下可观测 —— 折叠态下所有轮本来就只剩 1 行摘要，
/// 两个取值屏幕**逐字相同**（这条也已具名，见 PLAN I.53）。
#[test]
fn unfolding_a_completed_turn_costs_more_rows_only_when_expanded() {
    let folded = rows_with_fold(true, true);
    let unfolded = rows_with_fold(false, true);
    assert!(
        unfolded > folded,
        "展开态下，不折叠必须占**更多**行：folded={folded} unfolded={unfolded}"
    );

    /* 折叠态：两个取值必须**相同**（不是"更多"）——这条钉住"开关在折叠态无效果"这个事实，
     * 免得有人把它当回归。 */
    assert_eq!(
        rows_with_fold(true, false),
        rows_with_fold(false, false),
        "折叠态下 `fold_completed_turns` 不该有可观测差别（此时所有轮都只剩 1 行摘要）"
    );
}
