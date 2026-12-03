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
