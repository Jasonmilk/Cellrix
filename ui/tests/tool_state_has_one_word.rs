//! **工具状态词只有一个来源**（2026-12-06）：`[tool:…]` 写的是 `tool_state_word` 给的词，
//! 不是就地写字面量。曾经状态栏写 `ok`、轨迹面板写 `ended` —— 同一事件两个词。
//!
//! 判据打在**源码**上（这是结构约束，不是运行行为）：`app.rs` 里凡是给 `[tool:` 定状态的语句，
//! 都必须出现 `tool_state_word`，且不得出现 `"ok"` / `"failed"` 之类的就地字面量。
//!
//! 反样本：把状态栏改回 `if ok { "ok" } else { "failed" }` ⇒ 红（下面第二条断言）。

#[test]
fn the_tool_status_word_comes_from_the_shared_function() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs"))
        .expect("read ui/src/app.rs");
    let lines: Vec<&str> = src.lines().collect();

    // 每条 `[tool:` 文案的"窗口" = 该行 + 后 3 行（format! 的参数常写在下一行）
    let mut windows = 0;
    for (i, line) in lines.iter().enumerate() {
        if !line.contains("\"[tool:") {
            continue;
        }
        windows += 1;
        let end = (i + 4).min(lines.len());
        let window = lines[i..end].join("\n");
        assert!(
            window.contains("tool_state_word"),
            "第 {i} 条 [tool: 文案没有走 tool_state_word：\n{window}"
        );
        assert!(
            !window.contains("\"ok\""),
            "第 {i} 条 [tool: 文案就地写了 \"ok\"（状态词必须唯一）：\n{window}"
        );
    }
    assert!(windows >= 2, "只找到 {windows} 处 [tool: 文案 ⇒ 判据失效（这不等于通过）");
}
