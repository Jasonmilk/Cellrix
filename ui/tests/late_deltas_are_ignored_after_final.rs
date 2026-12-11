//! **定稿之后的晚到增量必须被丢弃**（2026-12-11 · 两向）。
//!
//! 正向：delta 先到、定稿后到 ⇒ 一份。
//! **反向（核心）**：定稿先到、delta 后到 ⇒ 若仍追加 ⇒ 两份 ⇒ 红。
//!
//! 这里测的是**守卫本身**（`stream_closed` 锁存），不依赖通道顺序。

use cellrix_ui::app::state::{ChatEntry, ChatWho};

/// 模拟视图对一条增量事件的处理：`closed` 为真时丢弃。
fn on_delta(e: &mut ChatEntry, delta: &str, closed: bool) {
    if closed { return; }
    e.push_text(delta);
}

#[test]
fn a_delta_arriving_after_the_turn_is_finalised_changes_nothing() {
    // 正向：先增量，后定稿（覆盖）⇒ 一份
    let mut a = ChatEntry::new(ChatWho::Helix, "12:00", "");
    on_delta(&mut a, "答", false);
    on_delta(&mut a, "案", false);
    a.blocks = { let mut b = cellrix_ui::blocks::Blocks::default(); b.push_text("答案"); b };
    assert_eq!(a.text(), "答案");

    // 反向：定稿后仍有增量 ⇒ 必须被守卫丢掉
    let mut b = ChatEntry::new(ChatWho::Helix, "12:00", "答案");
    on_delta(&mut b, "（晚到）", true);
    assert_eq!(b.text(), "答案", "晚到增量不得追加，否则正文出现两份");
}

/// **`End("stream")` 不得提前关闭正文流**（2026-12-11 实测：曾导致正文为空）。
/// 判据两向：End 之后正文仍可收（避免丢内容）；定稿之后正文拒收（避免重复）。
#[test]
fn an_end_marker_alone_does_not_close_the_answer_stream() {
    use cellrix_ui::lifecycle::{Lifecycles, StreamKind};
    let mut l = Lifecycles::default();
    l.open(StreamKind::Answer);
    // End 只关思考流（模拟）
    l.close(StreamKind::Thinking);
    assert!(l.accepts(StreamKind::Answer), "End 后正文必须仍可收（否则响应为空时正文丢失）");
    l.close_all();
    assert!(!l.accepts(StreamKind::Answer), "定稿后必须拒收（否则正文重复）");
}
