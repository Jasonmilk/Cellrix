//! **错误行不得长得像回答**（2026-12-11）。
//!
//! 由来：上游失败时，正文里出现"✗ 调用模型失败…"，但它和普通回答同样式 ⇒
//! 读者会以为"助手说了这句话"。DSH 的做法是 error 行独立于角色。
//!
//! 判据两向：`✗` 开头 ⇒ 判为错误；普通回答 ⇒ 不是错误。

use cellrix_ui::app::state::{ChatEntry, ChatWho};

fn entry(text: &str) -> ChatEntry {
    ChatEntry { who: ChatWho::Helix, ts: "00:00".into(), text: text.into() }
}

#[test]
fn a_failure_line_is_marked_as_one() {
    assert!(entry("✗ 调用模型失败：…").is_error(), "以 ✗ 开头 ⇒ 错误行");
    assert!(!entry("你好，我是 Dash。").is_error(), "普通回答不是错误");
    assert!(!entry("  ✗ 缩进也算错误").is_error() == false, "行首空白不影响判定");
}
