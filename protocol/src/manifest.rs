use serde::{Deserialize, Serialize};

/// Agent capability declaration (CAP protocol manifest endpoint)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityManifest {
    pub agent_name: String,
    pub version: String,
    pub actions: Vec<Action>,
    pub layout_hints: Option<LayoutHints>,
}

/// A single triggerable action
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Action {
    pub id: String,
    pub label: String,
    pub security_class: SecurityClass,
    /// HITL approval window duration in milliseconds.
    /// Present means lease extension is enabled.
    pub lease_ms: Option<u64>,
    /// JSON Schema defining the parameter structure
    pub parameters: serde_json::Value,
}

/// Security classification: distinguish normal actions and critical actions
/// that require explicit human confirmation
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SecurityClass {
    Normal,
    Critical,
}

/// Layout hints (optional, higher priority than implicit heuristics)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutHints {
    pub preferred_panels: Vec<String>,
    pub grid: Option<GridDefinition>,
}

/// Explicit grid layout definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GridDefinition {
    pub rows: Vec<GridSlot>,
}

/// Single layout slot
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GridSlot {
    pub id: String,
    pub constraint: SlotConstraint,
    /// **横向再分**（2026-12-06）：非空 ⇒ 本行按 `constraint` 拿到高度后，再按 `columns`
    /// 的 `Percentage` 横向切分。空 ⇒ 行为与 v1 完全一致（纯竖向堆叠）。
    ///
    /// 为什么必须有它：五区布局（侧栏 + 主区）**无法用纯竖行表达** —— 实测 `build_slots_from_grid`
    /// 只按行堆叠，`sidebar` 只能变成"上面一条"。加字段而不是改枚举，是为了让旧数据一字不改仍然成立。
    #[serde(default)]
    pub columns: Vec<GridSlot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotConstraint {
    Percentage(f64),
    FixedLines(u16),
    Min(u16),
}
