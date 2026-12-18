//! **记录区装配成本的读数**（2026-12-11）——用来决定"只重画最后一条消息"（P1-b）该不该现在做。
//!
//! 为什么要有它：P1-b 的收益是"少装配几行"，而**行数不是成本**，一帧的固定开销才是。
//! 没有这张表，做与不做都只能靠推演；有了这张表，覆盖不覆盖 P1-b 是一条可复算的判断。
//!
//! **默认不跑**（不是判据，是读数）：`#[ignore]`。
//! 手动：`cargo test -p cellrix-ui --test assembly_cost_reading -- --ignored --nocapture`
//!
//! 读法（2026-12-11 实测，120×34 记录面板，`TestBackend`）：
//! ```
//! msgs= 1 一帧 ≈ 2.89ms      ← 固定开销（边框 / 尾部输入与状态 / 后端 diff）
//! msgs= 2 一帧 ≈ 3.01ms
//! msgs= 4 一帧 ≈ 3.23ms
//! msgs= 8 一帧 ≈ 3.70ms
//! msgs=24 一帧 ≈ 4.03ms      ← 记录区已被 24 行填满
//! msgs=64 一帧 ≈ 4.04ms      ← 与 24 同（多出来的消息不画）
//! ```
//! ⇒ 边际成本 ≈ **0.05ms/条**，固定开销 ≈ **2.9ms** 占帧时间 ~72%。
//! ⇒ 即便做到"只重画最后一条"，本读数下最多省 ≈ 1.1ms（~28%），代价却是一份缓存状态
//!    （与"无隐式全局 / 事实单源"相抵）**和**一个新的失败模式（错偏移残影）。
//!
//! 结论与触发条件写在 `docs/PLAN-interactive-surface.md` 附录 I.9（延后，不是取消）。

use cellrix_protocol::{IntentApplier, NodeType};
use cellrix_ui::app::state::{ChatEntry, ChatWho};
use cellrix_ui::widgets::{ChatUiState, InputBoxWidget, WidgetContext};

#[test]
#[ignore = "reading, not a gate: prints per-frame assembly cost at several history sizes"]
fn per_frame_cost_at_several_history_sizes() {
    let node = IntentApplier::node(
        "history",
        NodeType::TextPanel,
        "对话",
        serde_json::json!({"history": true}),
    );
    /* 每条 ≈ 120 字（≈2 行 @100 宽）⇒ 24 条刚好填满 24 行记录区（真实上限，不是随便挑的数）。 */
    let body: String = "一二三四五六七八九十".repeat(12);
    let backend = ratatui::backend::TestBackend::new(120, 34);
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
            terminal_height: 34,
            zen_focus_node_id: None,
            active_overrides: Default::default(),
            config: cellrix_layout::LayoutConfig::default(),
        })
        .unwrap();

    for n_msgs in [1usize, 2, 4, 8, 24, 64] {
        let history: Vec<ChatEntry> = (0..n_msgs)
            .map(|i| {
                let who = if i % 2 == 0 { ChatWho::Driver } else { ChatWho::Helix };
                ChatEntry::new(who, "12:00", body.clone())
            })
            .collect();
        let chat = ChatUiState {
            unprojected: &[],
            history: &history,
            buffer: "",
            last_response: None,
            input_active: true,
            scroll: 0, scroll_max: None,
            thinking: "",
            thinking_expanded: false,
            thinking_scroll: 0,
            thinking_max_rows: 6, think_summary_chars: 96,
            input_only: false,
            fold_completed_turns: true,
        };
        let ctx = WidgetContext {
            theme: &theme,
            snapshot: &snap,
            layout: &layout,
            is_zen: false,
            focus_manager: &focus,
            chat: Some(&chat),
        };
        let n = 500;
        let t = std::time::Instant::now();
        for _ in 0..n {
            terminal
                .draw(|f| {
                    let w = InputBoxWidget::new(&node, &ctx, &chat);
                    f.render_widget(w, ratatui::layout::Rect::new(0, 0, 120, 34));
                })
                .unwrap();
        }
        eprintln!("BENCH msgs={n_msgs:2} 一帧 ≈ {:?}（纯正文）", t.elapsed() / n);
    }

    /* **真链形态**（2026-12-12 补）：每条消息都带 Reasoning + 两个 Tool 块，正文 ≈120 字。
     * 这正是 P1-b「只重画最后一条」要面对的真实负载——纯正文那组是无过程块的下界。 */
    for n_msgs in [4usize, 8, 16, 24, 200, 500, 2000] {
        let history: Vec<ChatEntry> = (0..n_msgs)
            .map(|i| {
                let who = if i % 2 == 0 { ChatWho::Driver } else { ChatWho::Helix };
                let mut e = ChatEntry::new(who, "12:00", "");
                e.blocks = {
                    let mut b = cellrix_ui::blocks::Blocks::default();
                    b.push_reasoning(&"想了一下这件事的来龙去脉，先看约束再看取舍。".repeat(3));
                    b.push_text(&body);
                    b.push_tool("calc", true, 12);
                    b.push_tool("weather", false, 40);
                    b
                };
                e
            })
            .collect();
        let chat = ChatUiState {
            unprojected: &[],
            history: &history,
            buffer: "",
            last_response: None,
            input_active: true,
            scroll: 0, scroll_max: None,
            thinking: "",
            thinking_expanded: false,
            thinking_scroll: 0,
            thinking_max_rows: 6,
            think_summary_chars: 96,
            input_only: false,
            fold_completed_turns: true,
        };
        let ctx = WidgetContext {
            theme: &theme,
            snapshot: &snap,
            layout: &layout,
            is_zen: false,
            focus_manager: &focus,
            chat: Some(&chat),
        };
        let n = 500;
        let t = std::time::Instant::now();
        for _ in 0..n {
            terminal
                .draw(|f| {
                    let w = InputBoxWidget::new(&node, &ctx, &chat);
                    f.render_widget(w, ratatui::layout::Rect::new(0, 0, 120, 34));
                })
                .unwrap();
        }
        eprintln!("BENCH msgs={n_msgs:2} 一帧 ≈ {:?}（过程块 + 工具块）", t.elapsed() / n);

        /* **滚到最旧一端**（2026-12-12）：窗口必须仍然只装配可见的那几条。 */
        if n_msgs >= 200 {
            let scrolled = ChatUiState { scroll: n_msgs.saturating_sub(24), scroll_max: None, ..chat };
            let ctx2 = WidgetContext { chat: Some(&scrolled), ..ctx };
            let t2 = std::time::Instant::now();
            for _ in 0..200 {
                terminal
                    .draw(|f| {
                        let w = InputBoxWidget::new(&node, &ctx2, &scrolled);
                        f.render_widget(w, ratatui::layout::Rect::new(0, 0, 120, 34));
                    })
                    .unwrap();
            }
            eprintln!(
                "BENCH msgs={n_msgs:2} 一帧 ≈ {:?}（滚到最旧一端）",
                t2.elapsed() / 200
            );
        }
    }
}
