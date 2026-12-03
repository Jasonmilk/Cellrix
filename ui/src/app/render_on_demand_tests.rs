//! 按需渲染的正反样本（2026-12-04 件庚 v3·修正 2）。
//!
//! 载体登记（`CONVERGENCE:123` 重裁注）：既有 `cellrix-ui` crate 内新增测试文件；面计数不变。
//! 不需要静默对端、不启动 mock-agent、不新端口/进程。

use super::{should_redraw, view_identity};
use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};

fn snap(label: &str) -> SemanticSnapshot {
    let mut s = IntentApplier::snapshot("ready");
    IntentApplier::push_node(
        &mut s,
        IntentApplier::node("n1", NodeType::TextPanel, label, serde_json::json!("body")),
    );
    s
}

/* ① 同内容、epoch 递增 ⇒ 视图身份不变 ⇒ 不重画（对端照常推帧） */
#[test]
fn the_same_content_under_a_new_epoch_does_not_redraw() {
    // epoch 不同、内容相同：identity 必须相等（`epoch_time` 不进视图身份）。
    // `IntentApplier::snapshot` 的 epoch 固定为 0 ⇒ 用「同样的内容、不同 epoch」的
    // 序列化再解析构造第二份，确保夹具真的换了 epoch（否则这条判据测不到东西）。
    let a = snap("Panel");
    let mut v = serde_json::to_value(&a).expect("serialize");
    v["epoch_time"] = serde_json::json!(a.epoch_time() + 1);
    let b: SemanticSnapshot = serde_json::from_value(v).expect("deserialize");
    assert_ne!(a.epoch_time(), b.epoch_time(), "夹具必须真的换 epoch");
    let h1 = view_identity(&a, 80, 24);
    let h2 = view_identity(&b, 80, 24);
    assert_eq!(h1, h2, "同内容不同 epoch ⇒ 视图身份必须相同");
    assert!(!should_redraw(Some(h1), h2, false, false), "无触发 ⇒ 不得重画");
}

/* 反样本：内容变 ⇒ 必须重画 */
#[test]
fn changed_content_does_redraw() {
    let h1 = view_identity(&snap("Panel"), 80, 24);
    let h2 = view_identity(&snap("Panel changed"), 80, 24);
    assert_ne!(h1, h2, "内容变 ⇒ 身份必须变");
    assert!(should_redraw(Some(h1), h2, false, false), "内容变 ⇒ 必须重画");
}

/* ② 首帧必画（不得白屏） */
#[test]
fn the_first_frame_always_draws() {
    let h = view_identity(&snap("Panel"), 80, 24);
    assert!(should_redraw(None, h, false, false), "首帧必须画");
}

/* ③ 输入事件 ⇒ 必须重画（体验完整性不得牺牲） */
#[test]
fn an_input_event_redraws_even_when_content_is_unchanged() {
    let h = view_identity(&snap("Panel"), 80, 24);
    assert!(should_redraw(Some(h), h, true, false), "输入事件必须重画");
}

/* ④ 可靠性事件（心跳超时 / StreamError / 断流）⇒ 必须重画，错误要显形 */
#[test]
fn a_reliability_event_redraws() {
    let h = view_identity(&snap("Panel"), 80, 24);
    assert!(should_redraw(Some(h), h, false, true), "可靠性事件必须重画");
}

/* ⑤ 尺寸变化改变视图身份（resize 也必须画） */
#[test]
fn a_resize_changes_the_identity() {
    let s = snap("Panel");
    assert_ne!(view_identity(&s, 80, 24), view_identity(&s, 100, 30), "换尺寸 ⇒ 身份变");
}

/* ═══ v3 补丁·修正 1：按事件分类，**不得把「可见但不在 rows() 里的状态」判成空闲** ═══ */

#[test]
fn a_cockpit_or_provetrack_update_redraws_even_when_the_snapshot_hash_is_unchanged() {
    // cockpit / prove_track / error 都不在 snap 里 ⇒ 只比 hash 会漏掉它们
    use super::should_redraw_kind;
    assert!(
        should_redraw_kind(None, 7, false, false, false),
        "首帧必须画"
    );
    assert!(
        !should_redraw_kind(Some(7), 7, false, false, false),
        "仅重复 Snapshot（hash 未变）⇒ 不画"
    );
    assert!(
        should_redraw_kind(Some(7), 7, true, false, false),
        "输入事件（改 input_buffer / active_view / 焦点）⇒ 必须画"
    );
    assert!(
        should_redraw_kind(Some(7), 7, false, true, false),
        "cockpit / prove_track 新值 ⇒ 必须画"
    );
    assert!(
        should_redraw_kind(Some(7), 7, false, false, true),
        "可靠性事件（心跳超时 / StreamError / 断流）⇒ 必须画"
    );
}
