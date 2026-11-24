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
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatWho {
    Driver,
    Helix,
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
    pub snapshot: Option<SemanticSnapshot>,
    /// Anaphase cockpit projection (candidate G) — refreshed by the CLI
    /// poller; rendered by the cockpit widget when present.
    cockpit: Option<AgentSnapshot>,
    /// ProveTrack imprint state (Tuck audit chain) — refreshed by the CLI
    /// poller on filter submit / poll tick.
    pub prove_track: ProveTrackViewState,
    /// Which view is active (Ctrl+E toggles Cockpit/ProveTrack).
    pub active_view: ActiveView,
    pub error: Option<String>,
    pub focus_manager: FocusManager,
    pub last_heartbeat: Instant,
    slot_nodes: HashMap<String, Vec<String>>,
    active_slot_nodes: HashMap<String, String>,
    /// Slots the driver explicitly switched with Tab. Their cached active
    /// node is kept; untouched slots follow the layout-engine default
    /// (e.g. the needs_input input panel) on every frame.
    manual_slot_overrides: std::collections::HashSet<String>,
    is_zen_mode: bool,
    mouse_capture: bool,
    active_agents: Vec<String>,
    pub current_agent: Option<String>,
    /// Text input for a `needs_input` action (e.g. send_message): the
    /// target action id while typing, the typed buffer, and the last
    /// action response (the Helix reply) for display.
    pub input_action: Option<String>,
    /// Chat box focus: the input panel of the focused `needs_input` action
    /// button (send_message). Typed chars go to `input_buffer`, Enter sends,
    /// Esc blurs (draft kept). Always rendered as a fixed box at the bottom.
    pub chat_focused: bool,
    pub input_buffer: String,
    /// Conversation record — the same message flow the WebUI renders
    /// (who + timestamp + text), so TUI and WebUI stay isomorphic.
    pub chat_history: Vec<ChatEntry>,
    /// Last action response (the Helix reply) for the status line.
    pub last_response: Option<String>,
    /// Set at startup: once the first semantic snapshot arrives, the UI
    /// auto-focuses the agent-declared send_message button and opens its
    /// input panel, so the driver can type immediately without knowing the
    /// focus/Enter dance. Cleared after the first snapshot.
    pending_chat: bool,
}

impl AppState {
    pub fn is_zen_mode(&self) -> bool { self.is_zen_mode }
    pub fn mouse_capture(&self) -> bool { self.mouse_capture }
    pub fn pending_chat(&self) -> bool { self.pending_chat }
    pub(crate) fn set_zen_mode_inner(&mut self, v: bool) { self.is_zen_mode = v; }
    pub(crate) fn set_mouse_capture_inner(&mut self, v: bool) { self.mouse_capture = v; }
    pub(crate) fn set_pending_chat_inner(&mut self, v: bool) { self.pending_chat = v; }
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
            slot_nodes: HashMap::new(),
            active_slot_nodes: HashMap::new(),
            manual_slot_overrides: std::collections::HashSet::new(),
            is_zen_mode: false,
            mouse_capture: true,
            active_agents,
            current_agent,
            input_action: None,
            chat_focused: false,
            input_buffer: String::new(),
            chat_history: Vec::new(),
            last_response: None,
            // Auto-open the chat input once the agent's semantic tree
            // arrives (derived from the send_message ActionButton — the UI
            // never hardcodes the action id; the tree declares it).
            pending_chat: true,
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
        assert_eq!(state.input_action, None);
        assert!(!state.chat_focused);
        assert!(state.pending_chat());
        assert!(state.input_buffer.is_empty());
        assert!(state.chat_history.is_empty());
        assert_eq!(state.last_response, None);
    }

    #[test]
    fn input_lifecycle_is_plain_fields() {
        let mut state = AppState::new("test-agent".to_string());
        // opening the input for an action + typing is pure field state
        state.input_action = Some("send_message".to_string());
        state.chat_focused = true;
        state.input_buffer.push_str("hi helix");
        assert_eq!(state.input_action.as_deref(), Some("send_message"));
        assert!(state.chat_focused);
        assert_eq!(state.input_buffer, "hi helix");
        // send: keep focus for the conversation, store the reply
        state.input_buffer.clear();
        state.chat_history.push(ChatEntry {
            who: ChatWho::Driver,
            ts: "12:00".to_string(),
            text: "hi helix".to_string(),
        });
        state.chat_history.push(ChatEntry {
            who: ChatWho::Helix,
            ts: "12:00".to_string(),
            text: "hello driver".to_string(),
        });
        state.last_response = Some("hello driver".to_string());
        assert!(state.chat_focused);
        assert_eq!(state.chat_history.len(), 2);
        assert_eq!(state.last_response.as_deref(), Some("hello driver"));
        // blur: draft is kept, focus released
        state.chat_focused = false;
        state.input_action = None;
        assert!(!state.chat_focused);
    }

    #[test]
    fn test_set_cockpit_updates_projection() {
        let mut state = AppState::new("test-agent".to_string());
        assert!(state.cockpit().is_none());
        state.set_cockpit(AgentSnapshot::empty());
        assert!(state.cockpit().is_some());
    }
}
