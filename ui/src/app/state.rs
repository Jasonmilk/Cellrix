use std::collections::HashMap;
use std::time::Instant;
use cellrix_protocol::SemanticSnapshot;
use cellrix_protocol::anaphase::AgentSnapshot;
use cellrix_layout::FocusManager;
use crate::widgets::prove_track::ProveTrackViewState;

/// One chat message in the conversation record. TUI and WebUI render the
/// same conversation semantics: who, timestamp, text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatEntry {
    pub who: ChatWho,
    pub ts: String,
    /// **消息内部结构**（2026-12-11 · 对齐 DSH）：正文/思考/工具按**发生顺序**存放。
    /// 不再另存一份"整段正文"——`text()` 由它推导（事实单源）。
    pub blocks: crate::blocks::Blocks,
}

impl ChatEntry {
    /// 纯文本消息（用户发言、系统提示等）：等价于"一个 Text 块"。
    pub fn new(who: ChatWho, ts: impl Into<String>, text: impl Into<String>) -> Self {
        let mut blocks = crate::blocks::Blocks::default();
        blocks.push_text(&text.into());
        Self { who, ts: ts.into(), blocks }
    }

    /// 可见正文（由块推导）。
    pub fn text(&self) -> String { self.blocks.text() }

    /// 追加正文增量。
    pub fn push_text(&mut self, delta: &str) { self.blocks.push_text(delta); }

    /// 追加思考增量。
    pub fn push_reasoning(&mut self, delta: &str) { self.blocks.push_reasoning(delta); }

    /// **空记录**：一个字都没说（不是 `blocks.is_empty()`，见 `Blocks::has_content`）。
    /// 空记录不该留在对话里：它会被画成一个空助手气泡，也会让 `failure_status`
    /// 把「有一条记录」误读成「流已产出」。
    pub fn is_blank(&self) -> bool { !self.blocks.has_content() }

    /// **可见正文非空**：只有它才算「答案已由事件流提供」（思考/工具都不算答案）。
    pub fn has_answer_text(&self) -> bool { !self.text().is_empty() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatWho {
    Driver,
    Helix,
    System,
    Unknown,
}

/// Top-level view the driver is looking at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveView {
    /// The snapshot-driven cockpit (nodes / layout engine).
    Cockpit,
    /// The ProveTrack imprint panel (Tuck audit chain).
    ProveTrack,
}

/// Pure logical state machine for Cellrix UI.
/// Completely decoupled from physical terminal I/O (crossterm).
/// Extremely friendly to unit-testing and future WASM WebUI compilation.
pub struct AppState {
    snapshot: Option<SemanticSnapshot>,
    /// Anaphase cockpit projection (candidate G) — refreshed by the CLI
    /// poller; rendered by the cockpit widget when present.
    cockpit: Option<AgentSnapshot>,
    /// ProveTrack imprint state (Tuck audit chain) — refreshed by the CLI
    /// poller on filter submit / poll tick.
    prove_track: ProveTrackViewState,
    /// Which view is active (Ctrl+E toggles Cockpit/ProveTrack).
    active_view: ActiveView,
    error: Option<String>,
    focus_manager: FocusManager,
    last_heartbeat: Instant,
    /// 人确认落点（2026-12-03）：`(stream_path, period_id, time, gate_spec)`。
    /// **只由调用方显式注入**（CLI `--intent-*`），不从 env 隐式取、不读钟（`VISION:442`）。
    intent_sink: Option<(std::path::PathBuf, String, String, Option<String>)>,
    slot_nodes: HashMap<String, Vec<String>>,
    active_slot_nodes: HashMap<String, String>,
    /// Slots the driver explicitly switched with Tab. Their cached active
    /// node is kept; untouched slots follow the layout-engine default
    /// (e.g. the needs_input input panel) on every frame.
    manual_slot_overrides: std::collections::HashSet<String>,
    is_zen_mode: bool,
    mouse_capture: bool,
    active_agents: Vec<String>,
    current_agent: Option<String>,
    /// Text input for a `needs_input` action (e.g. send_message): the
    /// target action id while typing, the typed buffer, and the last
    /// action response (the Helix reply) for display.
    input_action: Option<String>,
    /// Chat box focus 是 **派生量**：`input_action.is_some()`（2026-12-06）。
    /// 以前它是独立布尔，两旗可以不一致 ⇒ 实测「`needs_input` 打开输入态时只设了
    /// `input_action`、没设 `chat_focused`」⇒ 打字进了缓冲却**屏上不显示**。
    input_buffer: String,
    /// Conversation record — the same message flow the WebUI renders
    /// (who + timestamp + text), so TUI and WebUI stay isomorphic.
    chat_history: Vec<ChatEntry>,
    /// Last action response (the Helix reply) for the status line.
    last_response: Option<String>,
    /// Set at startup: once the first semantic snapshot arrives, the UI
    /// auto-focuses the agent-declared send_message button and opens its
    /// input panel, so the driver can type immediately without knowing the
    /// focus/Enter dance. Cleared after the first snapshot.
    pending_chat: bool,
    /// 焦点是否由**人显式选择过**（Tab / Shift+Tab / 鼠标点击 / 槽位切换）。
    /// 首帧缺省 = false ⇒ 自动落到的第一个节点绝不能被当成人的选择；
    /// 置位后，后续 snapshot 的 `active_focus` 推荐不再抢回（2026-12-03 焦点契约）。
    focus_user_set: bool,
}

impl AppState {
    pub fn snapshot(&self) -> Option<&SemanticSnapshot> { self.snapshot.as_ref() }
    pub fn active_view(&self) -> ActiveView { self.active_view }
    pub fn error(&self) -> Option<&str> { self.error.as_deref() }
    pub fn current_agent(&self) -> Option<&str> { self.current_agent.as_deref() }
    pub fn last_heartbeat(&self) -> Instant { self.last_heartbeat }

    /// 刷新心跳时刻（收到响应即证明对端活着）。
    pub fn set_last_heartbeat_now(&mut self) { self.last_heartbeat = Instant::now(); }
    pub fn last_response(&self) -> Option<&str> { self.last_response.as_deref() }
    pub fn input_action(&self) -> Option<&str> { self.input_action.as_deref() }
    pub fn input_buffer(&self) -> &str { &self.input_buffer }
    pub fn chat_history(&self) -> &[ChatEntry] { &self.chat_history }
    pub fn focus_manager(&self) -> &FocusManager { &self.focus_manager }
    pub fn prove_track(&self) -> &ProveTrackViewState { &self.prove_track }
    pub(crate) fn focus_manager_mut(&mut self) -> &mut FocusManager { &mut self.focus_manager }
    pub(crate) fn prove_track_mut(&mut self) -> &mut ProveTrackViewState { &mut self.prove_track }
    pub(crate) fn input_buffer_mut(&mut self) -> &mut String { &mut self.input_buffer }
    pub(crate) fn chat_history_mut(&mut self) -> &mut Vec<ChatEntry> { &mut self.chat_history }
    pub fn chat_focused(&self) -> bool { self.input_action.is_some() }
    pub fn session_id_at(&self, idx: usize) -> Option<String> { let node = self.snapshot()?.semantic_tree().iter().find(|n| n.id() == "sessions")?; node.content().get("conversation_ids")?.as_array()?.get(idx)?.as_str().map(str::to_string) }
    pub fn session_period_at(&self, idx: usize) -> Option<String> { let node = self.snapshot()?.semantic_tree().iter().find(|n| n.id() == "sessions")?; node.content().get("period_ids")?.as_array()?.get(idx)?.as_str().map(str::to_string) }
    pub(crate) fn set_snapshot_inner(&mut self, v: Option<SemanticSnapshot>) { self.snapshot = v; }
    pub(crate) fn set_active_view_inner(&mut self, v: ActiveView) { self.active_view = v; }
    pub(crate) fn set_error_inner(&mut self, v: Option<String>) { self.error = v; }
    pub(crate) fn set_current_agent_inner(&mut self, v: Option<String>) { self.current_agent = v; }
    pub(crate) fn set_last_heartbeat_inner(&mut self, v: Instant) { self.last_heartbeat = v; }
    pub(crate) fn set_last_response_inner(&mut self, v: Option<String>) { self.last_response = v; }
    pub(crate) fn set_input_action_inner(&mut self, v: Option<String>) { self.input_action = v; }
    pub fn is_zen_mode(&self) -> bool { self.is_zen_mode }
    pub fn mouse_capture(&self) -> bool { self.mouse_capture }
    pub fn pending_chat(&self) -> bool { self.pending_chat }
    pub fn focus_user_set(&self) -> bool { self.focus_user_set }
    pub(crate) fn set_zen_mode_inner(&mut self, v: bool) { self.is_zen_mode = v; }
    pub(crate) fn set_mouse_capture_inner(&mut self, v: bool) { self.mouse_capture = v; }
    pub(crate) fn set_pending_chat_inner(&mut self, v: bool) { self.pending_chat = v; }
    pub(crate) fn set_focus_user_set_inner(&mut self, v: bool) { self.focus_user_set = v; }
    pub fn cockpit(&self) -> Option<&AgentSnapshot> { self.cockpit.as_ref() }
    pub fn slot_nodes(&self) -> &HashMap<String, Vec<String>> { &self.slot_nodes }
    pub fn active_slot_nodes(&self) -> &HashMap<String, String> { &self.active_slot_nodes }
    pub fn manual_slot_overrides(&self) -> &std::collections::HashSet<String> { &self.manual_slot_overrides }
    pub fn active_agents(&self) -> &[String] { &self.active_agents }

    pub(crate) fn set_slot_nodes_inner(&mut self, map: HashMap<String, Vec<String>>) { self.slot_nodes = map; }
    pub(crate) fn active_slot_nodes_inner_mut(&mut self) -> &mut HashMap<String, String> { &mut self.active_slot_nodes }
    pub(crate) fn manual_slot_overrides_inner_mut(&mut self) -> &mut std::collections::HashSet<String> { &mut self.manual_slot_overrides }
    pub(crate) fn active_agents_inner_mut(&mut self) -> &mut Vec<String> { &mut self.active_agents }
    pub(crate) fn set_cockpit_inner(&mut self, v: Option<AgentSnapshot>) { self.cockpit = v; }
}

impl AppState {
    /// Creates a new AppState initialized with the bootstrap agent.
    /// 显式注入确认落点（CLI 传给 App，不经 env）。
    pub fn set_intent_sink(&mut self, v: Option<(std::path::PathBuf, String, String, Option<String>)>) {
        self.intent_sink = v;
    }
    /// 只读访问（handler 用）。
    pub fn intent_sink(&self) -> Option<&(std::path::PathBuf, String, String, Option<String>)> {
        self.intent_sink.as_ref()
    }

    pub fn new(bootstrap_agent: String) -> Self {
        let mut active_agents = Vec::new();
        let current_agent = Some(bootstrap_agent.clone());
        active_agents.push(bootstrap_agent);

        Self {
            snapshot: None,
            cockpit: None,
            prove_track: ProveTrackViewState::default(),
            active_view: ActiveView::Cockpit,
            error: None,
            focus_manager: FocusManager::new(),
            last_heartbeat: Instant::now(),
            intent_sink: None,
            slot_nodes: HashMap::new(),
            active_slot_nodes: HashMap::new(),
            manual_slot_overrides: std::collections::HashSet::new(),
            is_zen_mode: false,
            mouse_capture: true,
            active_agents,
            current_agent,
            input_action: None,
            input_buffer: String::new(),
            chat_history: Vec::new(),
            last_response: None,
            // Auto-open the chat input once the agent's semantic tree
            // arrives (derived from the send_message ActionButton — the UI
            // never hardcodes the action id; the tree declares it).
            pending_chat: true,
            // 首帧缺省 ≠ 人的选择。
            focus_user_set: false,
        }
    }

    /// Update the cockpit projection (latest snapshot wins).
    pub fn set_cockpit(&mut self, snapshot: AgentSnapshot) {
        self.cockpit = Some(snapshot);
    }

    /// Replace the ProveTrack entries (chain order), keeping the selection
    /// clamped to the new length.
    pub fn set_prove_track(&mut self, query: cellrix_protocol::prove_track::ProveTrackQuery) {
        self.prove_track.entries = query.entries;
        self.prove_track.queried_by = query.queried_by;
        self.prove_track.error = None;
        self.prove_track.loading = false;
        if let Some(idx) = self.prove_track.selected {
            self.prove_track.selected =
                Some(idx.min(self.prove_track.entries.len().saturating_sub(1)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_starts_inert_but_pending_chat() {
        let state = AppState::new("test-agent".to_string());
        assert_eq!(state.input_action(), None);
        assert!(!state.chat_focused());
        assert!(state.pending_chat());
        assert!(!state.focus_user_set());
        assert!(state.input_buffer().is_empty());
        assert!(state.chat_history().is_empty());
        assert_eq!(state.last_response(), None);
    }

    #[test]
    fn input_lifecycle_is_plain_fields() {
        // 焦点是**派生量**：`input_action` 一置上就"在输入"，一清掉就"离开输入"。
        let mut state = AppState::new("test-agent".to_string());
        // opening the input for an action + typing is pure field state
        crate::app::writers::set_input_action(&mut state, Some("send_message".to_string()));
        crate::app::writers::push_input_str(&mut state, "hi helix");
        assert_eq!(state.input_action().as_deref(), Some("send_message"));
        assert!(state.chat_focused());
        assert_eq!(state.input_buffer(), "hi helix");
        // send: keep focus for the conversation, store the reply
        crate::app::writers::clear_input_buffer(&mut state);
        crate::app::writers::push_chat_entry(&mut state, ChatEntry::new(ChatWho::Driver, "12:00".to_string(), "hi helix".to_string()));
        crate::app::writers::push_chat_entry(&mut state, ChatEntry::new(ChatWho::Helix, "12:00".to_string(), "hello driver".to_string()));
        crate::app::writers::set_last_response(&mut state, Some("hello driver".to_string()));
        assert!(state.chat_focused());
        assert_eq!(state.chat_history().len(), 2);
        assert_eq!(state.last_response().as_deref(), Some("hello driver"));
        // blur: draft is kept, focus released（**只有一件事可做**：清 input_action）
        crate::app::writers::set_input_action(&mut state, None);
        assert!(!state.chat_focused());
    }

    #[test]
    fn test_set_cockpit_updates_projection() {
        let mut state = AppState::new("test-agent".to_string());
        assert!(state.cockpit().is_none());
        state.set_cockpit(AgentSnapshot::empty());
        assert!(state.cockpit().is_some());
    }
}

impl ChatEntry {
    /// **这行是一条错误**（2026-12-11）：正文以 `✗` 开头。
    /// 为什么按内容判而不是新加 `ChatWho::Error`：身份（谁说的）与状态（说成了没有）是两个轴；
    /// 把错误塞进"说话人"会让"谁说的"失真（DSH 的做法也是 error 行独立于角色）。
    pub fn is_error(&self) -> bool {
        self.text().trim_start().starts_with('✗')
    }
}
