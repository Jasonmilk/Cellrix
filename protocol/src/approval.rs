//! Critical approval 用户面类型（Cellrix 内部 action 通道）。
//!
//! 这些类型只承载 Anaphase 公开的 pending / resume 投影；不包含 approval handle，
//! 也不定义批准/拒绝/freeze 动作。未知或额外字段在 live-agent 解析入口 fail-closed。

use serde::{Deserialize, Serialize};

/// 公开的 pending 审批展示（对应 Anaphase 428 的公开字段，无 handle）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalPending {
    pub request_id: String,
    pub tool: String,
    pub expires_at_ms: u64,
    pub action_fingerprint: String,
    pub critical_reason: String,
    pub operator_hint: String,
}

/// 工具结果（对应 Anaphase `result` 对象）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalToolResult {
    pub ok: bool,
    #[serde(default)]
    pub data: serde_json::Value,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub duration_ms: u64,
}

/// 显式续接的结果投影。保留上游 HTTP 状态与 `executed` / `journal_error`，
/// 以便 UI 如实区分「执行前失败」与「工具已执行但 journal 落盘失败」。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalResumeOutcome {
    pub http_status: u16,
    pub status: String,
    pub success: bool,
    pub resumed: bool,
    pub executed: bool,
    pub pending: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
    pub request_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub journal_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub journal_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<ApprovalToolResult>,
    /// 仅当续接仍返回 428 pending 时携带，供 UI 保留/更新待批卡片。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_approval: Option<ApprovalPending>,
}
