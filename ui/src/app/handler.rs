use std::io::Write;
use std::sync::Arc;
use std::collections::HashMap;
use tokio::sync::{oneshot, Mutex};
use crossterm::event::{KeyCode, KeyModifiers, MouseEvent};
use cellrix_protocol::{ActionRequest, ActionResponse, NodeType};
use cellrix_transport::CapTransport;

use crate::UiError;
use super::state::{ActiveView, AppState};

/// Pure Rust high-performance Base64 encoder for OSC 52 physical bypass copying over SSH
pub fn base64_encode(data: &[u8]) -> String {
    const CHARSET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = match chunk.len() {
            3 => ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32),
            2 => ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8),
            1 => (chunk[0] as u32) << 16,
            _ => unreachable!(),
        };
        result.push(CHARSET[((b >> 18) & 63) as usize] as char);
        result.push(CHARSET[((b >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            result.push(CHARSET[((b >> 6) & 63) as usize] as char);
        } else {
            result.push('=');
        }
        if chunk.len() > 2 {
            result.push(CHARSET[(b & 63) as usize] as char);
        } else {
            result.push('=');
        }
    }
    result
}

/// Current local time as HH:MM (same rendering as the WebUI message ts).
pub(crate) fn now_hhmm() -> String {
    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Local time via libc tm (chrono-free, zero extra deps).
    let t = unsafe {
        let t = d as i64;
        let mut out = std::mem::zeroed::<libc::tm>();
        libc::localtime_r(&t, &mut out);
        out
    };
    format!("{:02}:{:02}", t.tm_hour, t.tm_min)
}

#[derive(Debug, Clone, Copy)]
pub struct KeyMap {
    pub exit: (KeyCode, KeyModifiers),
    pub zen_toggle: (KeyCode, KeyModifiers),
    pub focus_next: (KeyCode, KeyModifiers),
    pub focus_prev: (KeyCode, KeyModifiers),
    pub tab_next: (KeyCode, KeyModifiers),
    pub tab_prev: (KeyCode, KeyModifiers),
    pub agent_next: (KeyCode, KeyModifiers),
    pub agent_prev: (KeyCode, KeyModifiers),
    /// Toggle between the cockpit view and the ProveTrack imprint view.
    pub prove_track_toggle: (KeyCode, KeyModifiers),
}

impl Default for KeyMap {
    fn default() -> Self {
        Self {
            exit: (KeyCode::Char('c'), KeyModifiers::CONTROL),
            zen_toggle: (KeyCode::Char('o'), KeyModifiers::CONTROL),
            focus_next: (KeyCode::Tab, KeyModifiers::NONE),
            focus_prev: (KeyCode::Tab, KeyModifiers::SHIFT),
            tab_next: (KeyCode::Right, KeyModifiers::ALT),
            tab_prev: (KeyCode::Left, KeyModifiers::ALT),
            agent_next: (KeyCode::Char('n'), KeyModifiers::ALT),
            agent_prev: (KeyCode::Char('p'), KeyModifiers::ALT),
            prove_track_toggle: (KeyCode::Char('e'), KeyModifiers::CONTROL),
        }
    }
}

pub struct InputHandler;

impl InputHandler {
    /// Start a chat-input action without awaiting its response. The caller (run_loop)
    /// polls `CapTransport::try_take_action_response` and then calls
    /// `complete_send_response`. Returns Some(action_id) while that action is in flight.
    pub async fn begin_input_send(
        state: &mut AppState,
        transport: &mut Box<dyn CapTransport>,
    ) -> Result<Option<String>, UiError> {
        let action_id = state.input_action().map(|s| s.to_string()).unwrap_or_default();
        let message = crate::app::writers::take_input_buffer(state);
        if message.trim().is_empty() {
            crate::app::writers::set_last_response(state, Some("（先输入内容，再按 Enter 发送）".to_string()));
            crate::app::writers::set_input_action(state, Some(action_id));
            return Ok(None);
        }
        crate::app::writers::push_chat_entry(state, super::state::ChatEntry::new(super::state::ChatWho::Driver, now_hhmm(), message.clone()));
        let req = ActionRequest { action_id: action_id.clone(), parameters: serde_json::json!({ "message": message }), view_hash: None };
        match transport.start_action(req).await {
            Ok(()) => { crate::app::writers::set_input_action(state, Some(action_id.clone())); Ok(Some(action_id)) }
            Err(_) => {
                crate::app::writers::record_failure(state, "无法连接 agent", false);
                crate::app::writers::set_input_action(state, Some(action_id));
                Ok(None)
            }
        }
    }

    /// Apply an action response to the conversation/status state. Shared by the blocking
    /// handler path and the non-blocking run_loop path (same semantics, one place).
    pub fn complete_send_response(
        state: &mut AppState,
        action_id: &str,
        response: Result<ActionResponse, UiError>,
    ) {
        match response {
            Ok(ActionResponse::Success { message }) => {
                crate::app::writers::set_last_response(state, Some(format!("[chat:reply] {} 字", message.chars().count())));
                if let Some(last) = state.chat_history_mut().last_mut() {
                    if last.who == super::state::ChatWho::Helix {
                        last.blocks = { let mut b = crate::blocks::Blocks::default(); b.push_text(&message); b };
                    } else {
                        crate::app::writers::push_chat_entry(state, super::state::ChatEntry::new(super::state::ChatWho::Helix, now_hhmm(), message));
                    }
                } else {
                    crate::app::writers::push_chat_entry(state, super::state::ChatEntry::new(super::state::ChatWho::Helix, now_hhmm(), message));
                }
            }
            Ok(ActionResponse::Failure { error, recoverable }) => crate::app::writers::record_failure(state, &error, recoverable),
            Ok(ActionResponse::Pending { .. }) => crate::app::writers::set_last_response(state, Some("… 处理中 (pending)".to_string())),
            Ok(ActionResponse::ApprovalPending { pending }) => crate::app::writers::set_last_response(
                state,
                Some(format!("[approval:pending] {} · {}（请在真实 TTY 运行 tentacle-operator 后显式续接）", pending.tool, pending.request_id)),
            ),
            Ok(ActionResponse::ApprovalResume { outcome }) => crate::app::writers::set_last_response(
                state,
                Some(format!("[approval:resume] {} · HTTP {} · executed={}", outcome.status, outcome.http_status, outcome.executed)),
            ),
            Err(UiError::RequestTimeout) => crate::app::writers::record_failure(state, "等待 agent 响应超时", false),
            Err(_) => crate::app::writers::record_failure(state, "无法连接 agent", false),
        }
        crate::app::writers::set_input_action(state, Some(action_id.to_string()));
    }

    /// Routes and executes keystroke intents.
    pub async fn handle_key(
        mut state: &mut AppState,
        transport: &mut Box<dyn CapTransport>,
        req_map: &Arc<Mutex<HashMap<String, oneshot::Sender<ActionResponse>>>>,
        key_map: &KeyMap,
        code: KeyCode,
        modifiers: KeyModifiers,
    ) -> Result<Option<UiError>, UiError> {
        let key = (code, modifiers);

        // Text input mode (declarative `needs_input` action): typed chars,
        // Backspace, Enter (send) and Esc (cancel) are consumed here; all
        // other keys still fall through to the global keymap.
        if state.input_action().is_some() {
            match code {
                KeyCode::Char(c)
                    if modifiers == KeyModifiers::NONE
                        || modifiers == KeyModifiers::SHIFT => {
                    crate::app::writers::push_input_char(&mut state, c);
                    return Ok(None);
                }
                KeyCode::Backspace => {
                    crate::app::writers::pop_input_char(state);
                    return Ok(None);
                }
                /* 行编辑（2026-12-04）：终端用户对 Ctrl+U / Ctrl+W 有肌肉记忆
                 * （zellij / readline 同款）。以前按下去什么都不发生，人只能一个字符一个字符退。
                 * 二者都只作用于缓冲尾部 ⇒ 不需要光标状态，AppState 字段数不变。 */
                KeyCode::Char('u') if modifiers == KeyModifiers::CONTROL => {
                    crate::app::writers::clear_input_buffer(state);
                    return Ok(None);
                }
                KeyCode::Char('w') if modifiers == KeyModifiers::CONTROL => {
                    crate::app::writers::pop_input_word(state);
                    return Ok(None);
                }
                KeyCode::Enter => {
                    let action_id = state.input_action().map(|s| s.to_string()).unwrap_or_default();
                    let message = crate::app::writers::take_input_buffer(state);
                    // Empty draft guard: Enter on an empty box must not fire a
                    // blank request (keeps the box focused, honest hint).
                    if message.trim().is_empty() {
                        crate::app::writers::set_last_response(&mut state, Some("（先输入内容，再按 Enter 发送）".to_string()));
                        crate::app::writers::set_input_action(&mut state, Some(action_id.clone()));
                        return Ok(None);
                    }
                    // Driver message enters the conversation record first
                    // (isomorphic with the WebUI message flow).
                    crate::app::writers::push_chat_entry(&mut state, super::state::ChatEntry::new(super::state::ChatWho::Driver, now_hhmm(), message.clone()));
                    let req = ActionRequest {
                        action_id: action_id.clone(),
                        parameters: serde_json::json!({ "message": message }),
                        view_hash: None,
                    };
                    let response = Self::send_action_request(transport, req_map, req).await;
                    Self::complete_send_response(&mut state, &action_id, response);
                    return Ok(None);
                }
                KeyCode::Esc => {
                    // Blur the box; keep the draft so Esc is not destructive.
                    crate::app::writers::set_input_action(&mut state, None);
                    return Ok(None);
                }
                _ => {}
            }
        }

        // ProveTrack view: capture view-local keys before the global keymap.
        // Chat box still owns typing when focused; the ProveTrack keys are the
        // same physical keys, but scoped to the ProveTrack view only.
        if state.active_view() == ActiveView::ProveTrack {
            if state.prove_track().filter_input.is_some() {
                // In filter-typing mode: chars go to the filter buffer.
                match code {
                    KeyCode::Char(c)
                        if modifiers == KeyModifiers::NONE
                            || modifiers == KeyModifiers::SHIFT => {
                        crate::app::writers::prove_track_mut(state).filter_input.as_mut().unwrap().push(c);
                        return Ok(None);
                    }
                    KeyCode::Backspace => {
                        crate::app::writers::prove_track_mut(state).filter_input.as_mut().unwrap().pop();
                        return Ok(None);
                    }
                    KeyCode::Enter => {
                        let f = crate::app::writers::prove_track_mut(state)
                            .filter_input
                            .take()
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty());
                        crate::app::writers::prove_track_mut(&mut state).applied_filter = f;
                        crate::app::writers::prove_track_mut(state).reset_entries();
                        crate::app::writers::prove_track_mut(&mut state).loading = true;
                        return Ok(None);
                    }
                    KeyCode::Esc => {
                        crate::app::writers::prove_track_mut(&mut state).filter_input = None;
                        return Ok(None);
                    }
                    _ => {}
                }
            }
            match code {
                KeyCode::Up => {
                    let idx = state.prove_track().selected.unwrap_or(0);
                    if !state.prove_track().entries.is_empty() {
                        crate::app::writers::prove_track_mut(&mut state).selected = Some(idx.saturating_sub(1));
                    }
                    return Ok(None);
                }
                KeyCode::Down => {
                    let n = state.prove_track().entries.len();
                    let idx = state.prove_track().selected.unwrap_or(0);
                    if n > 0 {
                        crate::app::writers::prove_track_mut(&mut state).selected = Some((idx + 1).min(n - 1));
                    }
                    return Ok(None);
                }
                KeyCode::Char('f') if modifiers == KeyModifiers::NONE => {
                    crate::app::writers::prove_track_mut(&mut state).filter_input = Some(String::new());
                    return Ok(None);
                }
                KeyCode::Char('g') if modifiers == KeyModifiers::NONE => {
                    let n = state.prove_track().entries.len();
                    if n > 0 {
                        crate::app::writers::prove_track_mut(&mut state).selected = Some(n - 1);
                    }
                    return Ok(None);
                }
                KeyCode::Esc => {
                    crate::app::writers::set_active_view(&mut state, ActiveView::Cockpit);
                    return Ok(None);
                }
                _ => {}
            }
        }

        // Enter with no input mode: a selected action button still activates;
        // otherwise Enter opens the chat box (discoverable: press Enter, type).
        if code == KeyCode::Enter && modifiers == KeyModifiers::NONE && !state.chat_focused() {
            let button_selected = match state.focus_manager().current_focus() {
                Some(focused_id) => state
                    .snapshot()
                    .and_then(|snap| snap.semantic_tree().iter().find(|n| n.id() == focused_id))
                    .map(|n| *n.node_type() == NodeType::ActionButton)
                    .unwrap_or(false),
                None => false,
            };
            if !button_selected {
                crate::app::writers::set_input_action(&mut state, Some("send_message".to_string()));
                return Ok(None);
            }
        }

        if key == key_map.exit {
            return Ok(Some(UiError::NormalExit));
        }
        if key == key_map.zen_toggle {
            crate::app::writers::set_zen_mode(state, !state.is_zen_mode());
            return Ok(None);
        }
        if key == key_map.focus_next {
            // 首帧缺省 ≠ 人的选择：只有人真的按了 Tab，后续 snapshot 的
            // `active_focus` 推荐才不许把焦点抢回去。
            crate::app::writers::set_focus_user_set(&mut state, true);
            crate::app::writers::focus_manager_mut(state).next();
            return Ok(None);
        }
        if key == key_map.focus_prev {
            crate::app::writers::set_focus_user_set(&mut state, true);
            crate::app::writers::focus_manager_mut(state).prev();
            return Ok(None);
        }
        if key == key_map.tab_next {
            Self::cycle_slot_active_node(state, 1);
            return Ok(None);
        }
        if key == key_map.tab_prev {
            Self::cycle_slot_active_node(state, -1);
            return Ok(None);
        }
        if key == key_map.agent_next {
            Self::cycle_active_agent(state, transport, req_map, 1).await;
            return Ok(None);
        }
        if key == key_map.agent_prev {
            Self::cycle_active_agent(state, transport, req_map, -1).await;
            return Ok(None);
        }
        if key == key_map.prove_track_toggle {
            let next_view = match state.active_view() {
                ActiveView::Cockpit => ActiveView::ProveTrack,
                ActiveView::ProveTrack => ActiveView::Cockpit,
            };
            crate::app::writers::set_active_view(&mut state, next_view);
            return Ok(None);
        }

        match code {
            KeyCode::Esc => {
                // Esc clears text copy selection
            }
            KeyCode::Char('t') if modifiers == KeyModifiers::CONTROL => {
                crate::app::writers::set_mouse_capture(state, !state.mouse_capture());
                let mut stdout = std::io::stdout();
                if state.mouse_capture() {
                    let _ = crossterm::execute!(stdout, crossterm::event::EnableMouseCapture);
                } else {
                    let _ = crossterm::execute!(stdout, crossterm::event::DisableMouseCapture);
                }
            }
            KeyCode::Enter => {
                /* 无 `action_id` 的按钮：**不派发**，只写一句具名读数（见下面 None 分支）。 */
                let mut none_note: Option<String> = None;
                if let Some(focused_id) = state.focus_manager().current_focus() {
                    if let Some(snap) = &state.snapshot() {
                        if let Some(node) = snap.semantic_tree().iter().find(|n| n.id() == focused_id) {
                            if *node.node_type() == NodeType::ActionButton {
                                /* **没有 action_id 就**不派发**（2026-12-12）**：旧代码把缺失值补成
                                 * `"unknown"` 再发出去 —— 那等于替 agent **编了一个动作名**，
                                 * 请求必失败而屏上只会显示"没反应"。现在：具名拒绝，不伪造。
                                 * （同构口径：人看得见 ⇒ agent 必须能按下；按不下就要说出来，不是假装按了。） */
                                let action_id = match node
                                    .content()
                                    .get("action_id")
                                    .and_then(|v| v.as_str())
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                {
                                    Some(a) => a.to_string(),
                                    /* 借用冲突：`snap` 还借着 `state` ⇒ 先把要说的话算出来，出块再写。 */
                                    None => {
                                        let what = format!(
                                            "[action:no-id] 未派发：按钮 {} 没有 action_id",
                                            node.id()
                                        );
                                        none_note = Some(what);
                                        String::new()
                                    }
                                };

                                /* 2026-12-03（件乙''·格 3①）：**真人确认**走既有派发。
                                 * 三样都由调用方显式给（流路径 / period / 时间 + 门规格），
                                 * 这里不读 env、不读钟；写的是库层唯一入口 `apply()`。 */
                                /* Q6（2026-12-03）：**由 agent 声明**，不由 UI 自建 ——
                                 * 节点内容带 `confirm: true`（可附 `reason_scope`）即走确认派发；
                                 * `action_id == "confirm_intent"` 保留为兼容写法（既有夹具用）。 */
                                let declared_confirm = node
                                    .content()
                                    .get("confirm")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(false);
                                let reason_scope = node
                                    .content()
                                    .get("reason_scope")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                if declared_confirm || action_id == "confirm_intent" || action_id == "reject_intent" {
                                    let sink = state.intent_sink().cloned();
                                    match sink {
                                        None => crate::app::writers::set_error(
                                            &mut state,
                                            Some("未注入 intent 流：确认按钮不落行（--intent-stream/--intent-period/--intent-time）".into()),
                                        ),
                                        Some((path, period, time, gate_spec)) => {
                                            let intent = cellrix_protocol::physical_intent::PhysicalIntent {
                                                direction: Some("inbound".into()),
                                                source: action_id.clone(),
                                                action: "ACTIVATE".into(),
                                                value: serde_json::json!({
                                                    "by": "human",
                                                    "via": "tui",
                                                    "reason_scope": reason_scope,
                                                }),
                                                intent_hint: None,
                                            };
                                            // 门：`reject:<理由>` 时具名拒；空理由不得静默（与 CLI 同判据）
                                            /* 三态（件丙 C）：`cancel` 是**第三态**，与 reject 可区分 ——
                                             * 不落行，但 `gate:"cancel"`、理由「已取消」；不复用空理由判据。 */
                                            let cancelled = gate_spec.as_deref() == Some("cancel");
                                            let reject_reason = gate_spec
                                                .as_deref()
                                                .and_then(|g| g.strip_prefix("reject:"))
                                                .map(|r| r.trim().to_string());
                                            let result = if cancelled {
                                                Err(cellrix_protocol::physical_intent::Refusal {
                                                    gate: "cancel".into(),
                                                    reason: "已取消（cancel）：人撤回，未落行".into(),
                                                })
                                            } else { match &reject_reason {
                                                Some(r) if r.is_empty() => Err(
                                                    cellrix_protocol::physical_intent::Refusal {
                                                        gate: "confirm".into(),
                                                        reason: "空理由的拒绝与静默丢弃同义".into(),
                                                    },
                                                ),
                                                Some(r) => Err(cellrix_protocol::physical_intent::Refusal {
                                                    gate: "confirm".into(),
                                                    reason: r.clone(),
                                                }),
                                                None => {
                                                    let gate = cellrix_protocol::physical_intent::AllowAll;
                                                    cellrix_protocol::physical_intent::apply(
                                                        &path, &period, &time, &intent, &gate,
                                                    )
                                                }
                                            }};
                                            /* 三态都写**状态栏标记**（2026-12-04 P1.2）：状态栏每帧都渲染，
                                             * `accept|reject|cancel` 各给一个可区分的 `[confirm:<gate>]` 前缀。 */
                                            match result {
                                                Ok(a) => {
                                                    crate::app::writers::set_last_response(
                                                        &mut state,
                                                        Some(format!("[confirm:accept] {}", a.id)),
                                                    );
                                                    crate::app::writers::set_error(
                                                        &mut state,
                                                        Some(format!("confirmed {} (appended={})", a.id, a.appended)),
                                                    )
                                                }
                                                Err(e) => {
                                                    crate::app::writers::set_last_response(
                                                        &mut state,
                                                        Some(format!("[confirm:{}] {}", e.gate, e.reason)),
                                                    );
                                                    crate::app::writers::set_error(
                                                        &mut state,
                                                        Some(format!("拒绝[{}]: {}", e.gate, e.reason)),
                                                    )
                                                }
                                            }
                                        }
                                    }
                                    return Ok(None);
                                }

                                let needs_input = node.content()
                                    .get("needs_input")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(false);
                                if needs_input {
                                    // Open the text input for this action;
                                    // Enter there sends the typed message.
                                    crate::app::writers::set_input_action(&mut state, Some(action_id.clone()));
                                    crate::app::writers::clear_input_buffer(&mut state);
                                    return Ok(None);
                                }

                                let req = ActionRequest {
                                    action_id,
                                    parameters: serde_json::json!({}),
                                    view_hash: None,
                                };

                                let response = Self::send_action_request(transport, req_map, req).await;
                                match response {
                                    Ok(ActionResponse::Success { message }) => {
                                        crate::app::writers::set_last_response(&mut state, Some(message));
                                    }
                                    Ok(ActionResponse::Failure { error, .. }) => {
                                        crate::app::writers::set_last_response(&mut state, Some(format!("(action failed: {error})")));
                                    }
                                    Ok(ActionResponse::Pending { .. }) => {
                                        crate::app::writers::set_last_response(&mut state, Some("(pending)".to_string()));
                                    }
                                    Ok(ActionResponse::ApprovalPending { pending }) => {
                                        crate::app::writers::set_last_response(&mut state, Some(format!("(approval pending: {} {})", pending.tool, pending.request_id)));
                                    }
                                    Ok(ActionResponse::ApprovalResume { outcome }) => {
                                        crate::app::writers::set_last_response(&mut state, Some(format!("(approval resume: {} HTTP {} executed={})", outcome.status, outcome.http_status, outcome.executed)));
                                    }
                                    Err(_) => crate::app::writers::set_last_response(&mut state, Some("(action failed)".to_string())),
                                }
                            }
                        }
                    }
                }
                /* 出块后**才**写（`snap` 的借用已结束）：没有 `action_id` ⇒ 一句具名读数，**不派发**。 */
                if let Some(what) = none_note {
                    crate::app::writers::set_last_response(&mut state, Some(what));
                    return Ok(None);
                }
            }
            _ => {}
        }

        Ok(None)
    }

    /// Handles mouse-clicking focus routing and ALT-click dragging copy-pastes over SSH (OSC 52).
    pub async fn handle_mouse(
        mut state: &mut AppState,
        renderer: &mut crate::Renderer,
        mouse: MouseEvent,
    ) {
        match mouse.kind {
            crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
                renderer.clear_selection();

                if let Some(clicked_node_id) = renderer.hit_test(mouse.column, mouse.row) {
                    crate::app::writers::set_focus_user_set(&mut state, true);
                    crate::app::writers::focus_manager_mut(&mut state).active_focus_id = Some(clicked_node_id);
                }
                /* 默认（不按 Alt）= 传统逐行/字符选择；按住 Alt = 框/容器（泳道）域。
                 * 以前这里**只有按 Alt 才把事件交给 renderer** ⇒ 默认模式下拖动根本不启动，松手什么也不会发生。
                 * 现在按下就启动，选择域由 renderer 按**按下那一刻**的修饰键决定。 */
                let _ = renderer.handle_mouse_event(mouse);
            }
            _ => {
                /* **普通拖拽不复制**（2026-12-11 owner 裁定）：默认拖放应是终端自身的文字选择；
                 * 只有按住 Alt 的"泳道选择"才由本程序接管并复制。 */
                let lane = mouse.modifiers.contains(crossterm::event::KeyModifiers::ALT);
                if renderer.is_selection_dragging() && lane {
                    if let Some(copied_text) = renderer.handle_mouse_event(mouse) {
                        let b64 = base64_encode(copied_text.as_bytes());
                        let osc52_sequence = format!("\x1b]52;c;{}\x07", b64);
                        let mut stdout = std::io::stdout();
                        let _ = stdout.write_all(osc52_sequence.as_bytes());
                        let _ = stdout.flush();

                        Self::write_clipboard(&copied_text);
                        crate::app::writers::set_last_response(
                            &mut state,
                            Some(crate::app::copy_marker(
                                Self::copied_columns(&copied_text),
                                copied_text.lines().count().max(1),
                            )),
                        );
                    }
                }
                /* 生命周期收口：拖动结束（无论是否抄到字）**立刻清选区**。
                 * 旧实现只在下一次按下时清 ⇒ 复制完屏幕上留着一块高亮，看着像画面坏了。 */
                if !renderer.is_selection_dragging() {
                    renderer.clear_selection();
                }
            }
        }
    }

    /// 复制了多少**列**：宽字符占两格，所以「字符数」和屏幕上量到的宽度不是一个数
    /// （`中文ABC` = 5 个字符、7 列）。回执要和人看到的东西对得上，用列。
    fn copied_columns(text: &str) -> usize {
        text.lines()
            .map(unicode_width::UnicodeWidthStr::width)
            .max()
            .unwrap_or(0)
    }

    /// 把文本放进系统剪贴板。**测试里是空操作**：无头环境访问系统剪贴板会卡住（实测挂死），
    /// 而判据要看的是「回执 + 选区已清」，不是系统剪贴板本身。
    fn write_clipboard(text: &str) {
        #[cfg(not(test))]
        {
            if let Ok(mut ctx) = arboard::Clipboard::new() {
                let _ = ctx.set_text(text);
            }
        }
        #[cfg(test)]
        {
            let _ = text;
        }
    }

    /// Cycles active agents, pushing sys_focus_swap downstream for symmetrical background throttling.
    async fn cycle_active_agent(
        mut state: &mut AppState,
        transport: &mut Box<dyn CapTransport>,
        req_map: &Arc<Mutex<HashMap<String, oneshot::Sender<ActionResponse>>>>,
        delta: i32,
    ) {
        if state.active_agents().len() <= 1 {
            return;
        }

        /* `current_agent()` 返回 `Option<&str>`；这里再取一次引用会得到 `&&str`，
         * 于是 `.clone()` 实际克隆的是**引用**而不是字符串（编译器 warning 一直在报）。
         * 改成显式转成 `String`：语义是「记住当前是谁」，不是「记一个引用」。 */
        let current_active = match state.current_agent() {
            Some(ns) => ns.to_string(),
            None => return,
        };

        let current_idx = state.active_agents().iter().position(|a| a == &current_active).unwrap_or(0);
        let new_idx = if delta > 0 {
            (current_idx + 1) % state.active_agents().len()
        } else {
            if current_idx == 0 {
                state.active_agents().len() - 1
            } else {
                current_idx - 1
            }
        };

        let target_agent = state.active_agents()[new_idx].clone();
        crate::app::writers::set_current_agent(&mut state, Some(target_agent.clone()));

        let swap_req = ActionRequest {
            action_id: "sys_focus_swap".to_string(),
            parameters: serde_json::json!({ "namespace": target_agent }),
            view_hash: None,
        };
        let _ = Self::send_action_request(transport, req_map, swap_req).await;
    }

    fn cycle_slot_active_node(state: &mut AppState, delta: i32) {
        let focused_id = match state.focus_manager().current_focus() {
            Some(id) => id.to_string(),
            None => return,
        };

        let (slot_id, nodes) = match state.slot_nodes().iter().find(|(_, nodes)| nodes.contains(&focused_id)) {
            Some((sid, nodes)) => (sid.clone(), nodes.clone()),
            None => return,
        };

        if nodes.is_empty() {
            return;
        }

        let current_active = state.active_slot_nodes().get(&slot_id).cloned();
        let current_idx = match current_active {
            Some(ref id) => nodes.iter().position(|n| n == id).unwrap_or(0),
            None => 0,
        };

        let new_idx = if delta > 0 {
            (current_idx + 1) % nodes.len()
        } else {
            if current_idx == 0 {
                nodes.len() - 1
            } else {
                current_idx - 1
            }
        };

        let new_active = nodes[new_idx].clone();
        crate::app::writers::insert_active_slot_node(state, slot_id.clone(), new_active.clone());
        // The driver explicitly chose this slot's node: keep it until the
        // driver switches again (untouched slots follow the layout default).
        crate::app::writers::insert_manual_slot_override(state, slot_id);
        // 人显式切了槽位 ⇒ 后续 snapshot 的推荐焦点不抢回。
        crate::app::writers::set_focus_user_set(state, true);

        if let Some(snap) = &state.snapshot() {
            let focusable_ids: Vec<String> = snap
                .semantic_tree()
                .iter()
                .filter(|n| {
                    matches!(
                        *n.node_type(),
                        NodeType::StateTree
                            | NodeType::TextPanel
                            | NodeType::ActionButton
                            | NodeType::CodeDiff
                            | NodeType::Unknown
                    )
                })
                .map(|n| n.id().to_string())
                .collect();

            if focusable_ids.contains(&new_active) {
                crate::app::writers::focus_manager_mut(state).rebuild(focusable_ids, Some(&new_active));
            }
        }
    }

    /// **选一段经历继续**（或空 id = 新会话）：发送稳定的 conversation_id，不发送易漂移的序号。
    pub async fn send_resume_session(
        transport: &mut Box<dyn CapTransport>,
        req_map: &Arc<Mutex<HashMap<String, oneshot::Sender<ActionResponse>>>>,
        conversation_id: &str,
        period_id: &str,
    ) {
        let req = ActionRequest {
            action_id: "resume_session".into(),
            parameters: serde_json::json!({ "conversation_id": conversation_id, "period_id": period_id }),
            view_hash: None,
        };
        let r = Self::send_action_request(transport, req_map, req).await;
        if std::env::var("CELLRIX_KEY_TRACE").is_ok() {
            eprintln!("[key] resume sent -> {:?}", r.map(|a| format!("{a:?}")).map_err(|e| e.to_string()));
        }
    }

    async fn send_action_request(
        transport: &mut Box<dyn CapTransport>,
        req_map: &Arc<Mutex<HashMap<String, oneshot::Sender<ActionResponse>>>>,
        req: ActionRequest,
    ) -> Result<ActionResponse, UiError> {
        let req_id = format!(
            "{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        );

        let (tx, _rx) = oneshot::channel();
        req_map.lock().await.insert(req_id, tx);

        let response = transport.send_action(req).await?;
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cellrix_protocol::{ActionRequest, ActionResponse, CapabilityManifest};
    use cellrix_transport::{CapTransport, TransportError, TransportStream};
    use std::pin::Pin;
    use std::sync::Mutex as StdMutex;
    use tokio_stream::Stream;

    struct RecordingTransport {
        sent: Arc<StdMutex<Vec<String>>>,
    }
    #[async_trait::async_trait]
    impl CapTransport for RecordingTransport {
        async fn connect(&mut self) -> Result<(CapabilityManifest, TransportStream), TransportError> {
            Err(TransportError::NotImplemented("mock".to_string()))
        }
        async fn send_action(&mut self, request: ActionRequest) -> Result<ActionResponse, TransportError> {
            self.sent.lock().unwrap().push(request.parameters["message"].as_str().unwrap_or("").to_string());
            Ok(ActionResponse::Success { message: "ok".to_string() })
        }
    }



    /// 复制回执里的数量必须是**列**（和屏上量到的宽度一致），不是字符数：
    /// `中文ABC` = 5 字符但 **7 列**。用字符数会让人以为少抄了两格。
    #[test]
    fn the_copy_receipt_counts_columns_not_characters() {
        assert_eq!(InputHandler::copied_columns("中文ABC"), 7, "3 个汉字各占 2 列 + 3 个 ASCII");
        assert_eq!(InputHandler::copied_columns("abc"), 3);
        assert_eq!(InputHandler::copied_columns("中文\nabc"), 4, "多行取最宽那行");
        assert_eq!(InputHandler::copied_columns(""), 0);
        // 反样本：字符数是多少（用来钉住「这两个数确实不同」）
        assert_eq!("中文ABC".chars().count(), 5, "字符数 5 ≠ 列数 7");
    }

    /// 行编辑：Ctrl+U 清空整行、Ctrl+W 删掉末尾一个词；**普通 u / w 仍然只是打字**（反样本）。
    #[tokio::test]
    async fn line_editing_keys_do_what_terminal_users_expect() {
        let mut state = AppState::new("t".to_string());
        crate::app::writers::set_input_action(&mut state, Some("send_message".to_string()));
        let mut transport: Box<dyn CapTransport> = Box::new(RecordingTransport {
            sent: Arc::new(StdMutex::new(Vec::new())),
        });
        let req_map = Arc::new(Mutex::new(HashMap::new()));
        let key_map = KeyMap::default();

        for c in "hello brave world".chars() {
            InputHandler::handle_key(
                &mut state, &mut transport, &req_map, &key_map,
                KeyCode::Char(c), KeyModifiers::NONE,
            )
            .await
            .unwrap();
        }
        assert_eq!(state.input_buffer(), "hello brave world");

        // 反样本：普通 u 只是打字，不是清空
        InputHandler::handle_key(
            &mut state, &mut transport, &req_map, &key_map,
            KeyCode::Char('u'), KeyModifiers::NONE,
        )
        .await
        .unwrap();
        assert_eq!(state.input_buffer(), "hello brave worldu", "普通 u 必须只是打字");

        // Ctrl+W：只删末尾这个词
        InputHandler::handle_key(
            &mut state, &mut transport, &req_map, &key_map,
            KeyCode::Char('w'), KeyModifiers::CONTROL,
        )
        .await
        .unwrap();
        assert_eq!(state.input_buffer(), "hello brave ", "Ctrl+W 只删末尾一个词：{:?}", state.input_buffer());

        // Ctrl+U：整行清空
        InputHandler::handle_key(
            &mut state, &mut transport, &req_map, &key_map,
            KeyCode::Char('u'), KeyModifiers::CONTROL,
        )
        .await
        .unwrap();
        assert!(state.input_buffer().is_empty(), "Ctrl+U 必须清空整行");

        // 清空之后仍在输入模式（继续打字不必再按 Enter 开框）
        assert!(state.pending_chat(), "清行不得退出输入模式");
    }

    #[tokio::test]
    async fn chat_typing_records_conversation_and_sends() {
        // Input mode (the chat panel opened for the needs_input action):
        // typing needs no Enter arm.
        let mut state = AppState::new("t".to_string());
        crate::app::writers::set_input_action(&mut state, Some("send_message".to_string()));
        assert!(state.pending_chat());
        let sent = Arc::new(StdMutex::new(Vec::new()));
        let mut transport: Box<dyn CapTransport> = Box::new(RecordingTransport { sent: sent.clone() });
        let req_map = Arc::new(Mutex::new(HashMap::new()));
        let key_map = KeyMap::default();

        // Type "ping" directly.
        for c in ['p', 'i', 'n', 'g'] {
            InputHandler::handle_key(&mut state, &mut transport, &req_map, &key_map, KeyCode::Char(c), KeyModifiers::NONE)
                .await
                .unwrap();
        }
        assert_eq!(state.input_buffer(), "ping");

        // Enter sends the draft, records the conversation (driver + helix),
        // and keeps the box focused.
        InputHandler::handle_key(&mut state, &mut transport, &req_map, &key_map, KeyCode::Enter, KeyModifiers::NONE)
            .await
            .unwrap();
        assert!(state.input_buffer().is_empty());
        assert!(state.chat_focused());
        assert_eq!(state.chat_history().len(), 2);
        assert_eq!(state.chat_history()[0].who, crate::app::state::ChatWho::Driver);
        assert_eq!(state.chat_history()[0].text(), "ping");
        assert_eq!(state.chat_history()[1].who, crate::app::state::ChatWho::Helix);
        assert_eq!(state.chat_history()[1].text(), "ok");
        // 状态行现在只报"收到回复"与字数（正文在记录里），不再重复正文
        assert_eq!(state.last_response().as_deref(), Some("[chat:reply] 2 字"));
        assert_eq!(*sent.lock().unwrap(), vec!["ping"]);
    }
}

#[cfg(test)]
#[path = "handler_confirm_tests.rs"]
mod confirm_intent_tests;
