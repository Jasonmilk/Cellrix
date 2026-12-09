//! **标签条真的画成标签**（2026-12-06）：渲染层判据，不需要活链。
//!
//! 判据：画出的行里必须出现 `[ tool:calc ✓ 12ms ·tentacle ]`；三种状态的**形状**都在屏上；
//! 空标签数组时给"（没有标签）"而不是一行空白。
//! 反样本：把 `state` 忽略（全画 ✓）⇒ 第二条断言红。

use cellrix_protocol::{IntentApplier, NodeType};
use cellrix_ui::{FocusManager, Renderer};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

fn paint(snap: &cellrix_protocol::SemanticSnapshot) -> String {
    let backend = TestBackend::new(100, 14);
    let mut terminal = Terminal::new(backend).unwrap();
    let focus = FocusManager::default();
    let mut r = Renderer::new();
    terminal.draw(|f| {
        let _ = r.render(f, snap, None, (100, 14), &focus, std::collections::HashMap::new(), None, None, false, None);
    }).unwrap();
    r.painted_rows().join("\n")
}

fn painted(content: serde_json::Value) -> Vec<String> {
    let mut snap = IntentApplier::snapshot("ready");
    let mut n = IntentApplier::node("tags_1", NodeType::TagStrip, "工具", content);
    IntentApplier::set_slot_binding(&mut n, Some("main".into()));
    IntentApplier::push_node(&mut snap, n);
    let backend = TestBackend::new(80, 10);
    let mut terminal = Terminal::new(backend).unwrap();
    let focus = FocusManager::default();
    let mut r = Renderer::new();
    terminal
        .draw(|f| {
            let _ = r.render(f, &snap, None, (80, 10), &focus, std::collections::HashMap::new(), None, None, false, None);
        })
        .unwrap();
    r.painted_rows().to_vec()
}

#[test]
fn tool_states_are_drawn_as_distinct_labels() {
    let rows = painted(serde_json::json!({"tags":[
        {"label":"tool:calc","state":"ok","meta":"12ms","source":"tentacle"},
        {"label":"tool:weather","state":"fail","meta":"40ms","source":"tentacle"},
        {"label":"tool:memory_when","state":"running","source":"builtin"}
    ]}));
    let screen = rows.join("\n");
    assert!(screen.contains("[ tool:calc ✓ 12ms ·tentacle ]"), "成功标签必须逐字出现：\n{screen}");
    assert!(screen.contains('✗') && screen.contains('…'), "失败/运行中必须是不同形状：\n{screen}");
    assert_eq!(screen.matches('✓').count(), 1, "只有成功那条是 ✓");
}

#[test]
fn an_empty_strip_says_so_instead_of_drawing_nothing() {
    let screen = painted(serde_json::json!({"tags":[]})).join("\n");
    assert!(screen.contains("（没有标签）"), "空数组要有具名空态：\n{screen}");
}

/// **同一槽位放两个"过程"节点会怎样**（2026-12-06 设计检查）：
/// 轨迹区同时绑 `TextPanel`（思考/计划）与 `TagStrip`（工具标签）时，读者到底看得见哪个？
/// 判据：屏幕必须**同时**出现计划文本与标签（否则就是"一个吃掉另一个"，需要显式改设计）。
#[test]
fn a_text_panel_and_a_strip_in_one_slot_are_both_visible() {
    let mut snap = IntentApplier::snapshot("ready");
    let mut t = IntentApplier::node("trail_1", NodeType::TextPanel, "过程", serde_json::json!({"text":"计划: calc"}));
    IntentApplier::set_slot_binding(&mut t, Some("trajectory".into()));
    let mut g = IntentApplier::node("tags_1", NodeType::TagStrip, "工具", serde_json::json!({"tags":[{"label":"tool:calc","state":"ok","meta":"12ms"}]}));
    IntentApplier::set_slot_binding(&mut g, Some("trajectory".into()));
    IntentApplier::push_node(&mut snap, t);
    IntentApplier::push_node(&mut snap, g);

    let backend = TestBackend::new(80, 12);
    let mut terminal = Terminal::new(backend).unwrap();
    let focus = FocusManager::default();
    let mut r = Renderer::new();
    terminal.draw(|f| {
        let _ = r.render(f, &snap, None, (80, 12), &focus, std::collections::HashMap::new(), None, None, false, None);
    }).unwrap();
    let screen = r.painted_rows().join("\n");
    let has_text = screen.contains("计划: calc");
    let has_tag = screen.contains("tool:calc");
    assert!(has_text || has_tag, "至少一个要出现：\n{screen}");
    assert!(has_text && has_tag, "两个都必须可见（否则是静默吞掉一个）：\n{screen}");
}

/// **声明落空必须上屏**（2026-12-06）：`unbound_nodes` 只是数据时，没人看得见。
/// 判据：把节点绑到不存在的槽位 ⇒ legend 行出现 `[layout:1 unbound]`；不绑 ⇒ 不出现。
#[test]
fn a_fallen_back_binding_is_shown_in_the_legend() {
    let screen_with = {
        let mut snap = IntentApplier::snapshot("ready");
        let mut n = IntentApplier::node("bad", NodeType::TextPanel, "x", serde_json::json!({"text":"x"}));
        IntentApplier::set_slot_binding(&mut n, Some("nowhere".into()));
        IntentApplier::push_node(&mut snap, n);
        paint(&snap)
    };
    // 位置：**状态栏**（app 画），不是 legend（那里会被截断）。渲染器侧只保证**数据可见**。
    assert!(!screen_with.contains("[layout:"), "legend 不再承载该标记（避免被截断）");

    let screen_clean = {
        let mut snap = IntentApplier::snapshot("ready");
        let n = IntentApplier::node("ok", NodeType::TextPanel, "x", serde_json::json!({"text":"x"}));
        IntentApplier::push_node(&mut snap, n);
        paint(&snap)
    };
    assert!(!screen_clean.contains("[layout:"), "正常布局不得出现该标记");
}

/// 标记只在该出现时出现（纯函数判据）：0 条不画，>0 条画出条数。
#[test]
fn the_unbound_marker_is_absent_when_nothing_fell_back() {
    assert_eq!(cellrix_ui::app::unbound_marker(0), None, "0 条不得画标记");
    assert_eq!(cellrix_ui::app::unbound_marker(2).as_deref(), Some("[layout:2 unbound] "));
}
