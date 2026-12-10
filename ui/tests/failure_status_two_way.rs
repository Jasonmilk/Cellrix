//! **动作失败 ≠ 一定有错**（2026-12-10）。
//!
//! 场景：夹具走事件流时，动作路径如实返回 `Failure{recoverable}`——那表示
//! "答案另有来源"，不是失败。显示成红叉会让用户以为没答。
//!
//! 两向：流已产出 ⇒ 中性标记（不是错误）；流没产出 ⇒ 照旧报错。

use cellrix_ui::app::writers::failure_status;

#[test]
fn a_recoverable_failure_after_streamed_content_is_not_an_error() {
    let a = failure_status("动作定稿未接线", true, true);
    assert!(!a.contains("✗"), "流已产出 ⇒ 不得显示成错误：{a}");
    assert!(a.contains("[chat:stream]"), "必须说明答案来自事件流：{a}");

    let b = failure_status("连不上", false, true);
    assert!(b.contains("✗"), "不可恢复 ⇒ 必须报错：{b}");

    let c = failure_status("动作定稿未接线", true, false);
    assert!(c.contains("✗"), "没有任何流产出 ⇒ 必须报错：{c}");
}
