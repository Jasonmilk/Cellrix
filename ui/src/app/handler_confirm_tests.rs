//! 人确认派发的正反样本（2026-12-03 件乙''·格 A/B）。
//!
//! 载体登记（`CONVERGENCE:123` 重裁注）：既有 `cellrix-ui` crate 内新增测试文件；面计数不变。

use super::*;
use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};
use std::path::PathBuf;

struct NullTransport;
#[async_trait::async_trait]
impl CapTransport for NullTransport {
    async fn connect(
        &mut self,
    ) -> Result<(cellrix_protocol::CapabilityManifest, cellrix_transport::TransportStream), cellrix_transport::TransportError>
    {
        Err(cellrix_transport::TransportError::NotImplemented("null".into()))
    }
    async fn send_action(
        &mut self,
        _r: ActionRequest,
    ) -> Result<ActionResponse, cellrix_transport::TransportError> {
        Err(cellrix_transport::TransportError::NotImplemented("null".into()))
    }
}

fn stream(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ui-confirm-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_file(&p);
    p
}

/// 一份只有确认按钮的 state：按钮 action_id = `confirm_intent`。
fn state_with_confirm_button() -> AppState {
    let mut state = AppState::new("test".into());
    let mut snap = IntentApplier::snapshot("t");
    let mut btn = IntentApplier::node(
        "000-confirm-intent",
        NodeType::ActionButton,
        "确认这次操作",
        serde_json::json!({"action_id": "confirm_intent"}),
    );
    IntentApplier::set_focused(&mut btn, true);
    IntentApplier::push_node(&mut snap, btn);
    IntentApplier::set_active_focus(&mut snap, Some("000-confirm-intent".into()));
    crate::app::writers::set_snapshot(&mut state, Some(snap));
    crate::app::writers::focus_manager_mut(&mut state)
        .rebuild(vec!["000-confirm-intent".into()], Some("000-confirm-intent"));
    state
}

async fn press_enter(state: &mut AppState) {
    let mut transport: Box<dyn CapTransport> = Box::new(NullTransport);
    let req_map = Arc::new(Mutex::new(HashMap::new()));
    let km = KeyMap::default();
    let _ = InputHandler::handle_key(
        state,
        &mut transport,
        &req_map,
        &km,
        KeyCode::Enter,
        KeyModifiers::NONE,
    )
    .await;
}

#[tokio::test]
async fn pressing_enter_on_the_confirm_button_appends_one_row() {
    let p = stream("allow.jsonl");
    let mut state = state_with_confirm_button();
    state.set_intent_sink(Some((p.clone(), "ptui".into(), "2026-12-03T12:00:00Z".into(), None)));
    press_enter(&mut state).await;
    let rows = std::fs::read_to_string(&p).expect("必须写了一行");
    assert_eq!(rows.lines().count(), 1, "一次确认 = 一行：{rows}");
    assert!(rows.contains("ptui#0") || rows.contains("\"seq\":0"), "行里要有地址：{rows}");
    // 幂等：再按一次不增加行
    press_enter(&mut state).await;
    assert_eq!(std::fs::read_to_string(&p).unwrap().lines().count(), 1, "同参不重复写");
}

#[tokio::test]
async fn pressing_enter_with_a_rejecting_gate_writes_nothing() {
    let p = stream("reject.jsonl");
    let mut state = state_with_confirm_button();
    state.set_intent_sink(Some((p.clone(), "ptui".into(), "t".into(), Some("reject:人点了取消".into()))));
    press_enter(&mut state).await;
    assert!(!p.exists(), "被拒不得建流");
    // 只断言"没写"太弱：拒绝必须**具名**且带理由
    let err = state.error().unwrap_or_default();
    assert!(err.contains("拒绝[confirm]"), "必须具名 confirm：{err}");
    assert!(err.contains("人点了取消"), "理由必须逐字带出：{err}");
}

#[tokio::test]
async fn pressing_enter_with_an_empty_reason_writes_nothing() {
    for spec in ["reject:", "reject:   "] {
        let p = stream("empty.jsonl");
        let mut state = state_with_confirm_button();
        state.set_intent_sink(Some((p.clone(), "ptui".into(), "t".into(), Some(spec.into()))));
        press_enter(&mut state).await;
        assert!(!p.exists(), "空理由不得建流（spec={spec:?}）");
        let err = state.error().unwrap_or_default();
        assert!(err.contains("空理由"), "空理由必须具名（spec={spec:?}）：{err}");
        assert!(err.contains("拒绝[confirm]"), "具名 gate 也必须在（spec={spec:?}）：{err}");
    }
}

#[tokio::test]
async fn without_an_injected_sink_the_button_does_not_write() {
    let mut state = state_with_confirm_button();
    state.set_intent_sink(None);
    press_enter(&mut state).await;
    // 没注入 ⇒ 不许落行；错误必须进状态（不是静默）
    assert!(state.error().is_some(), "未注入必须显形");
}

/* ═══ Q6：确认由 agent 声明（confirm: true + reason_scope），不是 UI 自建 ═══ */

#[tokio::test]
async fn a_declared_confirm_button_dispatches_without_a_magic_action_id() {
    let p = stream("declared.jsonl");
    let mut state = AppState::new("test".into());
    let mut snap = IntentApplier::snapshot("t");
    let mut btn = IntentApplier::node(
        "000-confirm",
        NodeType::ActionButton,
        "Approve the pending change",
        serde_json::json!({"action_id": "approve_change", "confirm": true, "reason_scope": "high_risk_write"}),
    );
    IntentApplier::set_focused(&mut btn, true);
    IntentApplier::push_node(&mut snap, btn);
    crate::app::writers::set_snapshot(&mut state, Some(snap));
    crate::app::writers::focus_manager_mut(&mut state)
        .rebuild(vec!["000-confirm".into()], Some("000-confirm"));
    state.set_intent_sink(Some((p.clone(), "pq".into(), "2026-12-03T13:00:00Z".into(), None)));

    press_enter(&mut state).await;
    let rows = std::fs::read_to_string(&p).expect("声明式确认必须能落行");
    assert_eq!(rows.lines().count(), 1, "{rows}");
    assert!(rows.contains("high_risk_write"), "reason_scope 必须进事实：{rows}");
    assert!(rows.contains("approve_change"), "来源取 agent 声明的 action_id：{rows}");
}

/* ═══ 件丙 C 硬要求：三态 `accept | reject | cancel`，且 cancel 与 reject 可区分 ═══ */

#[tokio::test]
async fn the_third_state_cancel_writes_nothing_and_is_distinguishable_from_reject() {
    let p = stream("cancel.jsonl");
    let mut state = state_with_confirm_button();
    state.set_intent_sink(Some((p.clone(), "pc".into(), "t".into(), Some("cancel".into()))));
    press_enter(&mut state).await;
    assert!(!p.exists(), "cancel 不得落行");
    let err = state.error().unwrap_or_default();
    assert!(err.contains("拒绝[cancel]"), "必须是 cancel 这一态：{err}");
    assert!(err.contains("已取消"), "理由必须说清是撤回：{err}");
    assert!(!err.contains("拒绝[confirm]"), "cancel 不得冒充 reject：{err}");
}

/* ═══════════ 2026-12-03 · 真链路焦点契约（不是「手动 rebuild」的夹具级绿） ═══════════ */

/// 与 anaphase `src/ci144/mod.rs:273-345` **同形状**的快照：
/// `cognitive-loop`(StateTree) 在最前，`send-message`(needs_input) 居中，
/// `confirm-action`(confirm:true) 在后；`active_focus` 由调用方给。
fn anaphase_like_snapshot(active_focus: Option<&str>) -> SemanticSnapshot {
    let mut snap = IntentApplier::snapshot("t");
    IntentApplier::push_node(&mut snap, IntentApplier::node(
        "cognitive-loop", NodeType::StateTree, "Cognitive Loop",
        serde_json::json!("Perception -> PreAssessment -> Reasoning -> Execution"),
    ));
    IntentApplier::push_node(&mut snap, IntentApplier::node(
        "status", NodeType::TextPanel, "Status",
        serde_json::json!({ "mode": "running", "state": "partner" }),
    ));
    IntentApplier::push_node(&mut snap, IntentApplier::node(
        "send-message", NodeType::ActionButton, "Send message",
        serde_json::json!({ "action_id": "send_message", "needs_input": true }),
    ));
    IntentApplier::push_node(&mut snap, IntentApplier::node(
        "confirm-action", NodeType::ActionButton, "Confirm pending action",
        serde_json::json!({
            "action_id": "confirm_intent",
            "confirm": true,
            "reason_scope": "high_risk_write",
        }),
    ));
    IntentApplier::set_active_focus(&mut snap, active_focus.map(|s| s.to_string()));
    snap
}

/// 走**真实接缝**：`set_snapshot` → `apply_snapshot_focus`，不是手动 rebuild。
fn state_with_real_focus_chain(active: Option<&str>) -> AppState {
    let mut state = AppState::new("test".into());
    let snap = anaphase_like_snapshot(active);
    crate::app::writers::set_snapshot(&mut state, Some(snap.clone()));
    crate::app::writers::apply_snapshot_focus(&mut state, &snap);
    // 模拟 app.rs 首帧：agent 声明了推荐焦点 ⇒ 聊天框不打开、不吃 Enter。
    if active.is_some() {
        crate::app::writers::set_pending_chat(&mut state, false);
    }
    state
}

#[tokio::test]
async fn real_chain_enter_hits_the_agent_declared_confirm_button() {
    let p = stream("real-chain.jsonl");
    let mut state = state_with_real_focus_chain(Some("confirm-action"));
    assert_eq!(
        state.focus_manager().current_focus().as_deref(),
        Some("confirm-action"),
        "首帧必须落在 agent 声明的可寻址节点，不是 cognitive-loop"
    );
    assert_eq!(state.input_action(), None, "聊天框不得抢焦点 / 吃掉 Enter");
    assert!(!state.chat_focused());
    state.set_intent_sink(Some((p.clone(), "ptui".into(), "2026-12-03T12:00:00Z".into(), None)));
    press_enter(&mut state).await;
    let rows = std::fs::read_to_string(&p).expect("真链路 Enter 必须落一行");
    assert_eq!(rows.lines().count(), 1, "{rows}");
    assert!(rows.contains("confirm_intent"), "来源取 agent 声明的 action_id：{rows}");
    assert!(rows.contains("high_risk_write"), "reason_scope 必须进事实：{rows}");
}

#[tokio::test]
async fn human_tab_is_not_stolen_by_the_next_snapshot() {
    let mut state = state_with_real_focus_chain(Some("confirm-action"));
    let mut transport: Box<dyn CapTransport> = Box::new(NullTransport);
    let req_map = Arc::new(Mutex::new(HashMap::new()));
    let km = KeyMap::default();
    let _ = InputHandler::handle_key(
        &mut state, &mut transport, &req_map, &km,
        KeyCode::Tab, KeyModifiers::NONE,
    ).await;
    let after_tab = state.focus_manager().current_focus();
    assert_ne!(after_tab.as_deref(), Some("confirm-action"), "Tab 必须真的移动焦点");
    assert!(state.focus_user_set(), "Tab 必须置位「人的选择」");
    // 下一帧仍带推荐焦点，不得抢回。
    let snap = anaphase_like_snapshot(Some("confirm-action"));
    crate::app::writers::apply_snapshot_focus(&mut state, &snap);
    assert_eq!(state.focus_manager().current_focus(), after_tab, "人的焦点不被推荐覆盖");
}

#[test]
fn a_status_string_in_active_focus_cannot_be_a_focus_target() {
    // 格 A 之前 `active_focus = Some(state_str)` 的回归反样本。
    let state = state_with_real_focus_chain(Some("partner"));
    assert_ne!(state.focus_manager().current_focus().as_deref(), Some("partner"));
    assert_eq!(
        state.focus_manager().current_focus().as_deref(),
        Some("send-message"),
        "越界值必须被忽略，兜底到首个可激活按钮（不是 StateTree）"
    );
}

#[test]
fn no_recommendation_still_lands_on_an_activatable_node() {
    let state = state_with_real_focus_chain(None);
    assert_eq!(state.focus_manager().current_focus().as_deref(), Some("send-message"));
    assert_ne!(state.focus_manager().current_focus().as_deref(), Some("cognitive-loop"));
}
