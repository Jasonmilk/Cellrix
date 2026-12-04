use serde::{Deserialize, Serialize};
use crate::{CapabilityManifest, SemanticSnapshot};

/// Events that an Agent pushes to Cellrix over the transport.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum AgentEvent {
    /// Agent's initial capability manifest (must be the first event after handshake).
    Manifest(CapabilityManifest),
    /// A full state snapshot for the UI to render.
    Snapshot(SemanticSnapshot),
    /// Periodic liveness signal.
    Heartbeat { epoch: u64 },
    /// An error that caused the event stream to terminate.
    StreamError(String),

    /* ── v2 追加（**只能追加，不许插中间**：msgpack 按声明序，插中间会让既有索引漂移；
     *    anaphase 的 vendored 副本由 K18 判据要求逐字段含顺序一致）。 ── */
    /// 一轮开始（AG-UI `RUN_STARTED`）。
    RunStarted { thread_id: String, run_id: String },
    /// 流式正文开始（AG-UI `TEXT_MESSAGE_START`）。
    TextMessageStart { message_id: String, role: String },
    /// 流式正文**增量**（AG-UI `TEXT_MESSAGE_CONTENT`）：是 delta，不是全量。
    TextMessageContent { message_id: String, delta: String },
    /// 流式正文结束（AG-UI `TEXT_MESSAGE_END`）。
    TextMessageEnd { message_id: String },
    /// 工具调用开始（AG-UI `TOOL_CALL_START`）。
    ToolCallStart { call_id: String, tool: String },
    /// 工具调用结束（AG-UI `TOOL_CALL_END`；`ok` 来自执行结果，不猜）。
    ToolCallEnd { call_id: String, ok: bool },
    /// 一轮结束（AG-UI `RUN_FINISHED`）；**不带 verdict**（verdict 不是 AG-UI 的 result/outcome）。
    RunFinished { thread_id: String, run_id: String },
}

impl AgentEvent {
    /// 把一串 `TextMessageContent` 的 **delta 累加**成正文。
    /// 判据用（M-1 ②）：累加结果必须与同一轮的 `Snapshot` 正文相等 —— 否则"流式"只是显示效果。
    pub fn accumulate_text(events: &[AgentEvent]) -> String {
        let mut out = String::new();
        for e in events {
            if let AgentEvent::TextMessageContent { delta, .. } = e {
                out.push_str(delta);
            }
        }
        out
    }

    /// 生命周期左端是否已出现、右端是否已出现（M-1 ①）。
    pub fn lifecycle_bounds(events: &[AgentEvent]) -> (bool, bool) {
        let started = events.iter().any(|e| matches!(e, AgentEvent::RunStarted { .. }));
        let finished = events.iter().any(|e| matches!(e, AgentEvent::RunFinished { .. }));
        (started, finished)
    }
}
