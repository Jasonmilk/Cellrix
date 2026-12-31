use serde::{Deserialize, Serialize};
use crate::{ApprovalPending, ApprovalResumeOutcome, ViewHash};

/// Action request triggered by the user or the system (CAPABILITY-13 / CIC13 action endpoint).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionRequest {
    pub action_id: String,
    pub parameters: serde_json::Value,
    /// View hash of the last rendered state before execution (used for CIC13 verification).
    pub view_hash: Option<ViewHash>,
}

/// Result of an action execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionResponse {
    Success { message: String },
    Failure { error: String, recoverable: bool },
    Pending { poll_id: String },
    /// Cellrix live-agent 识别到 Anaphase `/v1/chat` 428：结构化 pending，非通用 Failure。
    ApprovalPending { pending: ApprovalPending },
    /// Cellrix live-agent 对显式 `resume_approval` 的结果投影（含 428 仍 pending、403/404/409/500 等）。
    ApprovalResume { outcome: ApprovalResumeOutcome },
}
