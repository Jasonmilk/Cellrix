use serde::{Deserialize, Serialize};
use crate::LayoutHints;

/// One projected conversation entry. The writer is the memory layer (Helix-Mind);
/// the body (anaphase) may only carry it unchanged. `seq` is the stable anchor
/// across the projection and the event log; timestamps stay out of the projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatEntry {
    seq: u64,
    role: ChatRole,
    text: String,
}

impl ChatEntry {
    pub fn seq(&self) -> u64 { self.seq }
    pub fn role(&self) -> ChatRole { self.role }
    pub fn text(&self) -> &str { &self.text }
}

/// Roles a projected conversation entry may carry. Unknown values must degrade,
/// never break deserialization (old/new producers can overlap during rollout).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatRole {
    Driver,
    Helix,
    System,
    #[serde(other)]
    Unknown,
}

/// A bounded, watermark-carrying view of one conversation. `entries` is the
/// requested tail window; `as_of_seq` is the last event reflected; `has_more`
/// says older entries exist outside the window (fetch them on demand, never
/// copy the whole history into every snapshot).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationView {
    #[serde(default)]
    entries: Vec<ChatEntry>,
    #[serde(default)]
    as_of_seq: u64,
    #[serde(default)]
    has_more: bool,
}

impl ConversationView {
    pub fn entries(&self) -> &[ChatEntry] { &self.entries }
    pub fn as_of_seq(&self) -> u64 { self.as_of_seq }
    pub fn has_more(&self) -> bool { self.has_more }
}

/// Agent 的状态投影（CAP协议 snapshot端点）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "crate::intent::SnapshotWire")]
pub struct SemanticSnapshot {
    epoch_time: u64,
    status: String,
    metrics: serde_json::Value,
    semantic_tree: Vec<SemanticNode>,
    active_focus: Option<String>,
    layout_overrides: Option<LayoutHints>,
    /// PFP-xCF14 物理特征（4 字节，可选）
    ///
    /// CI-144 v2.0 协议家族的物理特征层，携带 Risk-Level/Modality/Stance 等
    /// 物理安全元数据。Cellrix 作为"皮肤"，可以消费并展示这些特征。
    ///
    /// 向后兼容：旧快照不包含此字段，反序列化时为 None。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pfp: Option<[u8; 4]>,
    /// SAP-xCF14 安全证明（28 字节，可选）
    ///
    /// CI-144 v2.0 协议家族的安全证明层，携带 Seq-Counter/PAH-Hash/PAH-Signature。
    /// 低安全场景可省略，仅发送 PFP。
    ///
    /// 向后兼容：旧快照不包含此字段，反序列化时为 None。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sap: Option<[u8; 28]>,
    /// Bounded conversation projection from the memory layer (optional for
    /// old producers; absence is rendered as `[chat:unprojected]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    conversation: Option<ConversationView>,
}

/// 语义树中的单个节点
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "crate::intent::NodeWire")]
pub struct SemanticNode {
    id: String,
    node_type: NodeType,
    label: String,
    content: serde_json::Value,
    slot_binding: Option<String>,
    focused: bool,
}

/// 节点类型（未知类型安全降级）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    StateTree,
    TextPanel,
    ActionButton,
    ProgressBar,
    CodeDiff,
    Metrics,
    /// **标签条**（2026-12-06）：一条一条的"事实标签"，例如 `tool:calc ✓ 12ms`。
    /// 为什么不是字符串：标签要**可样式化**（成功/失败/来源），而字符串只能整行一种颜色；
    /// WebUI 将来画 chips 用的也是同一份 `{"tags":[…]}` 数据（一事实两种表达）。
    TagStrip,
    /// 未知节点类型（容错解析时使用）
    #[serde(other)]
    Unknown,
}

impl SemanticNode {
    pub(crate) fn from_parts(id: String, node_type: NodeType, label: String, content: serde_json::Value,
                             slot_binding: Option<String>, focused: bool) -> Self {
        Self { id, node_type, label, content, slot_binding, focused }
    }
    pub fn id(&self) -> &str { &self.id }
    pub fn node_type(&self) -> &NodeType { &self.node_type }
    pub fn label(&self) -> &str { &self.label }
    pub fn content(&self) -> &serde_json::Value { &self.content }
    pub fn slot_binding(&self) -> Option<&str> { self.slot_binding.as_deref() }
    pub fn focused(&self) -> bool { self.focused }
    pub(crate) fn set_content_inner(&mut self, v: serde_json::Value) { self.content = v; }
    pub(crate) fn set_slot_binding_inner(&mut self, v: Option<String>) { self.slot_binding = v; }
    pub(crate) fn set_focused_inner(&mut self, v: bool) { self.focused = v; }
}

impl From<crate::intent::NodeWire> for SemanticNode {
    fn from(w: crate::intent::NodeWire) -> Self {
        Self::from_parts(w.id, w.node_type, w.label, w.content, w.slot_binding, w.focused)
    }
}

impl SemanticSnapshot {
    pub fn epoch_time(&self) -> u64 { self.epoch_time }
    pub fn status(&self) -> &str { &self.status }
    pub fn metrics(&self) -> &serde_json::Value { &self.metrics }
    pub fn semantic_tree(&self) -> &[SemanticNode] { &self.semantic_tree }
    pub fn active_focus(&self) -> Option<&str> { self.active_focus.as_deref() }
    pub fn layout_overrides(&self) -> Option<&LayoutHints> { self.layout_overrides.as_ref() }
    pub fn pfp(&self) -> Option<&[u8; 4]> { self.pfp.as_ref() }
    pub fn sap(&self) -> Option<&[u8; 28]> { self.sap.as_ref() }
    pub fn conversation(&self) -> Option<&ConversationView> { self.conversation.as_ref() }
    pub(crate) fn from_parts(epoch_time: u64, status: String, semantic_tree: Vec<SemanticNode>,
                             active_focus: Option<String>, layout_overrides: Option<LayoutHints>) -> Self {
        Self { epoch_time, status, metrics: serde_json::Value::Null, semantic_tree, active_focus, layout_overrides, pfp: None, sap: None, conversation: None }
    }
    pub(crate) fn set_semantic_tree_inner(&mut self, v: Vec<SemanticNode>) { self.semantic_tree = v; }
    pub(crate) fn set_metrics(&mut self, v: serde_json::Value) { self.metrics = v; }
    pub(crate) fn push_node_inner(&mut self, n: SemanticNode) { self.semantic_tree.push(n); }
    pub(crate) fn set_active_focus_inner(&mut self, v: Option<String>) { self.active_focus = v; }
    /// View-only local patch (e.g. the TUI expands a session tree from a fetched slice).
    /// It replaces one node content in this in-memory snapshot; it is never persisted.
    pub fn set_node_content(&mut self, id: &str, content: serde_json::Value) -> bool {
        if let Some(n) = self.semantic_tree.iter_mut().find(|n| n.id() == id) { n.set_content_inner(content); true } else { false }
    }
    pub(crate) fn set_layout_overrides_inner(&mut self, v: Option<LayoutHints>) { self.layout_overrides = v; }
    /// 创建新的语义快照（默认无 PFP/SAP）
    pub fn new(epoch_time: u64, status: String) -> Self {
        Self {
            epoch_time,
            status,
            metrics: serde_json::Value::Null,
            semantic_tree: Vec::new(),
            active_focus: None,
            layout_overrides: None,
            pfp: None,
            sap: None,
            conversation: None,
        }
    }

    /// 设置 PFP 物理特征
    pub fn with_pfp(mut self, pfp_bytes: [u8; 4]) -> Self {
        self.pfp = Some(pfp_bytes);
        self
    }

    /// 设置 SAP 安全证明
    pub fn with_sap(mut self, sap_bytes: [u8; 28]) -> Self {
        self.sap = Some(sap_bytes);
        self
    }

    /// 解析 PFP（如果存在且有效）
    pub fn parse_pfp(&self) -> Option<crate::pfp::PFP> {
        self.pfp.and_then(|bytes| {
            let pfp = crate::pfp::PFP::from_bytes(bytes);
            if pfp.is_valid() { Some(pfp) } else { None }
        })
    }

    /// 解析 SAP（如果存在且有效）
    pub fn parse_sap(&self) -> Option<crate::sap::SAP> {
        self.sap.and_then(|bytes| {
            let sap = crate::sap::SAP::from_bytes(bytes);
            if sap.is_valid() { Some(sap) } else { None }
        })
    }

    /// 获取有效 Risk-Level（考虑 PFP 和 Rule 6 降级）
    pub fn effective_risk_level(&self) -> Option<crate::pfp::RiskLevel> {
        self.parse_pfp().map(|p| p.effective_risk_level())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pfp::{PFPBuilder, RiskLevel, Modality};
    use crate::sap::SAPBuilder;

    #[test]
    fn test_snapshot_new_default() {
        let snap = SemanticSnapshot::new(12345, "active".to_string());
        assert_eq!(snap.epoch_time, 12345);
        assert_eq!(snap.status, "active");
        assert!(snap.pfp.is_none());
        assert!(snap.sap.is_none());
        assert!(snap.semantic_tree.is_empty());
    }

    #[test]
    fn test_snapshot_with_pfp() {
        let pfp = PFPBuilder::new()
            .modality(Modality::Executive)
            .risk_level(RiskLevel::Critical)
            .build();
        let snap = SemanticSnapshot::new(100, "test".to_string())
            .with_pfp(*pfp.as_bytes());

        assert!(snap.pfp.is_some());
        let parsed = snap.parse_pfp().unwrap();
        assert_eq!(parsed.modality(), Modality::Executive);
        assert_eq!(parsed.risk_level(), RiskLevel::Critical);
    }

    #[test]
    fn test_snapshot_with_sap() {
        let sap = SAPBuilder::new().seq_counter(42).build();
        let snap = SemanticSnapshot::new(100, "test".to_string())
            .with_sap(*sap.as_bytes());

        assert!(snap.sap.is_some());
        let parsed = snap.parse_sap().unwrap();
        assert_eq!(parsed.seq_counter(), 42);
    }

    #[test]
    fn test_snapshot_with_pfp_and_sap() {
        let pfp = PFPBuilder::new()
            .risk_level(RiskLevel::Critical)
            .replay_enable(crate::pfp::ReplayEnable::Enabled)
            .build();
        let sap = SAPBuilder::new().seq_counter(100).build();
        let snap = SemanticSnapshot::new(200, "combined".to_string())
            .with_pfp(*pfp.as_bytes())
            .with_sap(*sap.as_bytes());

        assert!(snap.pfp.is_some());
        assert!(snap.sap.is_some());
        assert_eq!(snap.effective_risk_level(), Some(RiskLevel::Critical));
    }

    #[test]
    fn test_snapshot_invalid_pfp_returns_none() {
        let snap = SemanticSnapshot::new(100, "test".to_string())
            .with_pfp([0x00, 0x00, 0x00, 0x00]); // 无效魔数

        assert!(snap.pfp.is_some());
        assert!(snap.parse_pfp().is_none());
        assert!(snap.effective_risk_level().is_none());
    }

    #[test]
    fn test_snapshot_no_pfp_returns_none() {
        let snap = SemanticSnapshot::new(100, "test".to_string());
        assert!(snap.parse_pfp().is_none());
        assert!(snap.parse_sap().is_none());
        assert!(snap.effective_risk_level().is_none());
    }

    #[test]
    fn test_snapshot_rule6_replay_disabled() {
        // Replay-Enable=0, Risk-Level=Catastrophic → effective=Medium
        let pfp = PFPBuilder::new()
            .risk_level(RiskLevel::Catastrophic)
            .replay_enable(crate::pfp::ReplayEnable::Disabled)
            .build();
        let snap = SemanticSnapshot::new(100, "test".to_string())
            .with_pfp(*pfp.as_bytes());

        assert_eq!(snap.effective_risk_level(), Some(RiskLevel::Medium));
    }

    #[test]
    fn test_snapshot_serde_backward_compat() {
        // 旧格式 JSON（无 pfp/sap 字段）应该能正常反序列化
        let json = r#"{
            "epoch_time": 12345,
            "status": "active",
            "metrics": null,
            "semantic_tree": [],
            "active_focus": null,
            "layout_overrides": null
        }"#;

        let snap: SemanticSnapshot = serde_json::from_str(json).unwrap();
        assert_eq!(snap.epoch_time, 12345);
        assert!(snap.pfp.is_none());
        assert!(snap.sap.is_none());
    }

    #[test]
    fn test_snapshot_serde_with_pfp() {
        let pfp = PFPBuilder::new()
            .risk_level(RiskLevel::Critical)
            .replay_enable(crate::pfp::ReplayEnable::Enabled)
            .build();
        let snap = SemanticSnapshot::new(100, "test".to_string())
            .with_pfp(*pfp.as_bytes());

        let json = serde_json::to_string(&snap).unwrap();
        assert!(json.contains("\"pfp\""));

        let parsed: SemanticSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.pfp, snap.pfp);
        assert_eq!(parsed.effective_risk_level(), Some(RiskLevel::Critical));
    }

    #[test]
    fn test_snapshot_serde_skip_none_pfp() {
        // 无 PFP 时，序列化应跳过 pfp 字段
        let snap = SemanticSnapshot::new(100, "test".to_string());
        let json = serde_json::to_string(&snap).unwrap();
        assert!(!json.contains("\"pfp\""));
        assert!(!json.contains("\"sap\""));
        assert!(!json.contains("\"conversation\""));
    }

    #[test]
    fn conversation_projection_survives_the_wire() {
        let wire = serde_json::json!({
            "epoch_time": 7,
            "status": "active",
            "conversation": {
                "entries": [
                    {"seq": 1, "role": "driver", "text": "hi"},
                    {"seq": 2, "role": "helix", "text": "hello"},
                    {"seq": 3, "role": "system", "text": "note"}
                ],
                "as_of_seq": 3,
                "has_more": true
            }
        });
        let snap: SemanticSnapshot = serde_json::from_value(wire).unwrap();
        let c = snap.conversation().expect("conversation should be present");
        assert_eq!(c.as_of_seq(), 3);
        assert!(c.has_more());
        assert_eq!(c.entries().len(), 3);
        assert_eq!(c.entries()[0].seq(), 1);
        assert_eq!(c.entries()[0].role(), ChatRole::Driver);
        assert_eq!(c.entries()[1].role(), ChatRole::Helix);
        assert_eq!(c.entries()[2].role(), ChatRole::System);
        assert_eq!(c.entries()[1].text(), "hello");

        let back = serde_json::to_value(&snap).unwrap();
        assert_eq!(back["conversation"]["entries"][1]["seq"], 2);
        assert_eq!(back["conversation"]["as_of_seq"], 3);
        assert_eq!(back["conversation"]["has_more"], true);
    }

    #[test]
    fn conversation_absence_is_not_an_error_and_unknown_roles_degrade() {
        let old: SemanticSnapshot = serde_json::from_value(serde_json::json!({
            "status": "active"
        }))
        .unwrap();
        assert!(old.conversation().is_none());

        let unknown: SemanticSnapshot = serde_json::from_value(serde_json::json!({
            "status": "active",
            "conversation": {
                "entries": [{"seq": 0, "role": "something_new", "text": "x"}],
                "as_of_seq": 0,
                "has_more": false
            }
        }))
        .unwrap();
        let c = unknown.conversation().unwrap();
        assert_eq!(c.entries()[0].role(), ChatRole::Unknown);
    }
}

impl From<crate::intent::SnapshotWire> for SemanticSnapshot {
    fn from(w: crate::intent::SnapshotWire) -> Self {
        let mut snap = Self::from_parts(w.epoch_time, w.status,
            w.semantic_tree.into_iter().map(Into::into).collect(), w.active_focus, w.layout_overrides);
        snap.set_metrics(w.metrics);
        snap.pfp = w.pfp;
        snap.sap = w.sap;
        snap.conversation = w.conversation;
        snap
    }
}
