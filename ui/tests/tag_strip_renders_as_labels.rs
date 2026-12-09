//! **标签条真的画成标签**（2026-12-06）：渲染层判据，不需要活链。
//!
//! 判据：画出的行里必须出现 `[ tool:calc ✓ 12ms ·tentacle ]`；三种状态的**形状**都在屏上；
//! 空标签数组时给"（没有标签）"而不是一行空白。
//! 反样本：把 `state` 忽略（全画 ✓）⇒ 第二条断言红。

use cellrix_protocol::{IntentApplier, NodeType};
use cellrix_ui::{FocusManager, Renderer};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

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
