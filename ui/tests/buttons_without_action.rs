//! **人看得见、agent 按不下去** = 碳硅同构的破口（2026-12-12）。
//!
//! owner 的口径：同构 = 两侧对**同一份事实**直接下动作——agent 不需要 OCR、不需要点鼠标也能"按下 enter"。
//! ⇒ 屏上任何 `ActionButton` 都必须带**非空 `action_id`**；空 id 的按钮对 agent 是**不存在**的路径。
//!
//! 判据两向（纯函数）：
//!   有 `action_id` ⇒ 不算破口；空的/缺字段 ⇒ 算；非按钮节点缺 `action_id` **不算**（它本来就不能按）。

use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};
use cellrix_ui::app::buttons_without_action;

fn with_buttons(buttons: &[(&str, Option<&str>)]) -> SemanticSnapshot {
    let mut snap = IntentApplier::snapshot("ready");
    for (id, action) in buttons.iter() {
        let content = match action {
            Some(a) => serde_json::json!({ "text": "x", "action_id": a }),
            None => serde_json::json!({ "text": "x" }),
        };
        IntentApplier::push_node(&mut snap, IntentApplier::node(*id, NodeType::ActionButton, "B", content));
    }
    snap
}

#[test]
fn a_button_without_an_action_is_a_hole() {
    let snap = with_buttons(&[("ok_btn", Some("send_message")), ("dead_btn", None)]);
    assert_eq!(
        buttons_without_action(&snap),
        vec!["dead_btn".to_string()],
        "空 action_id 的按钮必须被点名（否则我只能靠眼睛看它有没有用）"
    );
}

#[test]
fn an_empty_string_action_is_a_hole_too() {
    let snap = with_buttons(&[("blank_btn", Some("  "))]);
    assert_eq!(
        buttons_without_action(&snap),
        vec!["blank_btn".to_string()],
        "空白串与缺失同义：都按不下去"
    );
}

#[test]
fn healthy_buttons_and_non_buttons_are_not_reported() {
    let snap = with_buttons(&[("ok_btn", Some("send_message"))]);
    assert!(buttons_without_action(&snap).is_empty(), "有 action_id 就不是破口");

    /* 非按钮节点没有 action_id 是**正常**的（面板本来就不能按）。 */
    let mut snap2 = IntentApplier::snapshot("ready");
    IntentApplier::push_node(
        &mut snap2,
        IntentApplier::node("panel", NodeType::TextPanel, "P", serde_json::json!({ "text": "x" })),
    );
    assert!(buttons_without_action(&snap2).is_empty(), "面板不该被算成破口");
}

/* ── **有 id，但 agent 没声明过**（同构的另一半，2026-12-12） ──
 *
 * 按钮带 `action_id` 只保证"有路可派发"；还得保证**这条路被 agent 声明过**
 * （`manifest.actions[]`）。夹具就踩过这一格：`chat` 面板派发 `send_message`，
 * 而 `mock-agent` 的 `actions[]` 里只写了 `scrape`/`critical_action`。
 */
fn manifest_with(ids: &[&str]) -> cellrix_protocol::CapabilityManifest {
    use cellrix_protocol::{Action, SecurityClass};
    cellrix_protocol::CapabilityManifest {
        agent_name: "t".into(),
        version: "0".into(),
        actions: ids
            .iter()
            .map(|id| Action {
                id: (*id).to_string(),
                label: (*id).to_string(),
                security_class: SecurityClass::Normal,
                lease_ms: None,
                parameters: serde_json::json!({}),
            })
            .collect(),
        layout_hints: None,
    }
}

#[test]
fn an_action_the_agent_never_declared_is_reported() {
    let snap = with_buttons(&[("btn", Some("send_message"))]);
    assert!(
        cellrix_ui::app::undeclared_actions(&snap, &manifest_with(&["send_message"])).is_empty(),
        "声明过的动作不该被报"
    );
    assert_eq!(
        cellrix_ui::app::undeclared_actions(&snap, &manifest_with(&["scrape"])),
        vec![("btn".to_string(), "send_message".to_string())],
        "没声明的动作必须被点名（否则「agent 能按下 enter」是没被声明过的路）"
    );
    assert_eq!(
        cellrix_ui::app::undeclared_actions(&snap, &manifest_with(&[])),
        vec![("btn".to_string(), "send_message".to_string())],
        "清单为空 ⇒ 一切派发都算未声明（不静默放行）"
    );
}
