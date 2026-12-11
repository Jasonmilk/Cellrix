use std::collections::HashMap;
use serde::Serialize;
use cellrix_protocol::{
    SemanticSnapshot, CapabilityManifest, NodeType, GridDefinition, SlotConstraint,
};
use crate::{LayoutError, LayoutRect};

/// Default slot identifier names. Zero magic strings.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DefaultSlotIds {
    pub sidebar: String,
    pub main: String,
    pub bottom: String,
}

/// Layout layout parameters and metrics. Zero magic numbers.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LayoutConfig {
    pub bottom_bar_height: u16,
    /// Height of the bottom slot when an action button declares
    /// needs_input=true (the input panel renders there). Larger than the
    /// plain button bar so the conversation record + input line fit.
    pub input_bar_height: u16,
    pub sidebar_width_ratio: f64,
    pub default_slot_ids: DefaultSlotIds,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            bottom_bar_height: 3,
            input_bar_height: 9,
            sidebar_width_ratio: 0.3,
            default_slot_ids: DefaultSlotIds {
                sidebar: "sidebar".into(),
                main: "main".into(),
                bottom: "bottom".into(),
            },
        }
    }
}

/// Input to the layout engine.
pub struct LayoutRequest {
    pub snapshot: SemanticSnapshot,
    pub manifest: Option<CapabilityManifest>,
    pub terminal_width: u16,
    pub terminal_height: u16,
    pub zen_focus_node_id: Option<String>,
    /// Optional overrides for active node per slot (e.g., from user tab switching).
    pub active_overrides: HashMap<String, String>,
    /// Configuration governing layout dimensions and slot defaults. Zero hardcoding!
    pub config: LayoutConfig,
}

/// Output of the layout engine.
#[derive(Debug, Clone, Serialize)]
pub struct LayoutOutput {
    /// Rectangles for all nodes (for mouse hit testing, etc.).
    pub node_rects: Vec<(String, LayoutRect)>,
    /// Logical slot rectangles.
    pub slot_rects: Vec<(String, LayoutRect)>,
    /// Currently visible node per slot (slot_id -> node_id).
    pub active_node_per_slot: HashMap<String, String>,
    /// All node IDs in each slot.
    pub slot_nodes: HashMap<String, Vec<String>>,
    /// **声明了绑定却没找到槽位**的节点（2026-12-06）：它们会按类型/第一个槽位回落，
    /// 但**必须被计数**——否则"节点没放对地方"与"放对了"在读数上完全相同。
    pub unbound_nodes: Vec<String>,
    /// **被出现条件挡下**的节点（2026-12-09）：条件不成立 ⇒ 不参与布局，但**必须被计数**
    /// —— 否则"按条件隐藏"与"根本没声明"在读数上完全相同。
    pub hidden_nodes: Vec<String>,
}

/// Lightweight layout specification extracted from either overrides or hints.
#[derive(Debug, Clone)]
enum LayoutSpec {
    Explicit(GridDefinition),
    Implicit,
}

pub struct LayoutEngine;

impl LayoutEngine {
    pub fn new() -> Self {
        Self
    }

    /// Compute layout based on the full override priority defined in CAP §3.1.
    pub fn compute(&mut self, req: &LayoutRequest) -> Result<LayoutOutput, LayoutError> {
        let spec = Self::select_spec(&req.snapshot, req.manifest.as_ref())?;
        
        // Allow slots to be mutable to inject Zen Mode state
        let mut slots = match spec {
            LayoutSpec::Explicit(grid) => Self::build_slots_from_grid(
                &grid,
                req.terminal_width,
                req.terminal_height,
            )?,
            LayoutSpec::Implicit => Self::build_implicit_slots(
                &req.snapshot.semantic_tree(),
                req.terminal_width,
                req.terminal_height,
                &req.config,
            ),
        };

        // 出现条件（2026-12-09）：不成立的节点**不参与布局**，但记名计数。
        let metrics = req.snapshot.metrics();
        let hidden_nodes: Vec<String> = req
            .snapshot
            .semantic_tree()
            .iter()
            .filter(|n| !crate::conditions::holds(n, metrics))
            .map(|n| n.id().to_string())
            .collect();
        let visible: Vec<cellrix_protocol::SemanticNode> = req
            .snapshot
            .semantic_tree()
            .iter()
            .filter(|n| crate::conditions::holds(n, metrics))
            .cloned()
            .collect();

        // Map nodes to slots (by slot_binding or type heuristic).
        let (node_to_slot, unbound_nodes) = Self::assign_nodes_to_slots(&visible, &slots, &req.config);

        // ==================== Zen Mode Interception ====================
        // If Zen Mode is active, find the slot belonging to the focused node,
        // expand its dimensions to 100%, and shrink other slots to 0.
        // ===============================================================
        if let Some(ref zen_node_id) = req.zen_focus_node_id {
            if let Some(zen_slot_id) = node_to_slot.get(zen_node_id).cloned() {
                for (slot_id, rect) in &mut slots {
                    if *slot_id == zen_slot_id {
                        *rect = LayoutRect {
                            x: 0,
                            y: 0,
                            width: req.terminal_width,
                            height: req.terminal_height,
                        };
                    } else {
                        *rect = LayoutRect {
                            x: 0,
                            y: 0,
                            width: 0,
                            height: 0,
                        };
                    }
                }
            }
        }
        // ===============================================================

        // Build slot_id -> sorted list of node IDs.
        let mut slot_nodes: HashMap<String, Vec<String>> = HashMap::new();
        for (node_id, slot_id) in &node_to_slot {
            slot_nodes.entry(slot_id.clone()).or_default().push(node_id.clone());
        }
        /* 2026-12-03 授权：让注释里的 "sorted" 成真。
         * `node_to_slot` 是 `HashMap`（遍历序每进程随机），而下面的缺省 active 取
         * `nodes.first()` ⇒ 同型节点争同一 slot 时赢家随机（实测：8 条同型 TextPanel
         * 两次独立进程给出不同 pane 标题）。按 `node_id` 字典序定序后，缺省选择只依赖
         * 状态本身。`active_overrides`（用户显式 tab 切换）与 `focused_hint` 优先级不变。 */
        for nodes in slot_nodes.values_mut() {
            nodes.sort();
        }

        // Determine active node per slot: first check user overrides, then focused hint,
        // then fall back to first node in slot.
        let mut active_node_per_slot: HashMap<String, String> = HashMap::new();
        for (slot_id, nodes) in &slot_nodes {
            if nodes.is_empty() {
                continue;
            }
            // User override has highest priority.
            if let Some(active) = req.active_overrides.get(slot_id) {
                if nodes.contains(active) {
                    active_node_per_slot.insert(slot_id.clone(), active.clone());
                    continue;
                }
            }
            // Use agent-suggested focused node if present in this slot.
            if let Some(focused) = req.snapshot.semantic_tree().iter()
                .find(|n| n.focused() && nodes.iter().any(|x| x == n.id()))
            {
                active_node_per_slot.insert(slot_id.clone(), focused.id().to_string());
                continue;
            }
            // Default: first node in the slot — but an agent-declared input
            // panel (needs_input action button) takes priority: the agent
            // asks for an input box, the UI gives it one. This makes the
            // chat panel the natural default on the bottom slot.
            let default_active = nodes
                .iter()
                .find(|id| {
                    req.snapshot.semantic_tree().iter().any(|n| {
                        n.id() == **id
                            && *n.node_type() == NodeType::ActionButton
                            && n.content()
                                .get("needs_input")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false)
                    })
                })
                .or_else(|| nodes.first())
                .cloned();
            active_node_per_slot.insert(slot_id.clone(), default_active.unwrap_or_default());
        }

        /* 2026-12-03 授权（同 607561f 的修法）：`node_to_slot` 是 `HashMap`，遍历序每进程随机
         * ⇒ `node_rects` 的**次序**也跟着随机（内容不变、被调用方打印出来就漂）。
         * 这里按 `node_id` 字典序定序：矩形内容一个字不改，只把次序变成状态的函数。 */
        let mut node_rects = Vec::new();
        let mut node_ids: Vec<&String> = node_to_slot.keys().collect();
        node_ids.sort();
        /* 2026-12-03（件己续·格 2a 判 (b)）：**同 slot 多节点此前共享同一 rect**
         * ⇒ 「物理同行被若干框隔开」在投影里根本没有几何可言（选择器只能取到第一个）。
         * 这里按 `node_id` 字典序把 slot rect **纵向等分**给该 slot 内的节点：
         * 纯投影扩展，不动 CI-144 契约（`GridDefinition` / `LayoutHints` 一字不改），
         * 一个节点一个 rect、次序确定、总高度不变。 */
        let mut by_slot: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for (node_id, slot_id) in &node_to_slot {
            by_slot.entry(slot_id.clone()).or_default().push((*node_id).clone());
        }
        for v in by_slot.values_mut() {
            v.sort();
        }
        for node_id in node_ids {
            let slot_id = &node_to_slot[node_id];
            let Some(slot_rect) = slots.iter().find(|(id, _)| id == slot_id).map(|(_, r)| *r) else {
                continue;
            };
            let peers = &by_slot[slot_id];
            let n = peers.len().max(1) as u16;
            let idx = peers.iter().position(|x| x == node_id).unwrap_or(0) as u16;
            /* **横向**等分（2026-12-04 件庚·格 1 纠偏）：owner 的「物理上同行、被框隔开」是
             * 同一 y 行、左右并排（不同 x、同 y、同 height）。上一版切的是高度（上下堆叠），
             * 方向反了 —— 夹具自证同行必须 `y` 相等。宽度按 n 切，最后一块吃余数，总宽不变。 */
            /* **侧栏纵向切分**（2026-12-11）：侧栏里的节点是"列表类"（会话、状态、账本），
             * 横向切会把每块压成几列宽 ⇒ 读不了。**按内容性质切**：侧栏竖切，其余横切。 */
            if slot_id == "sidebar" {
                let base_h = slot_rect.height / n;
                let rem_h = slot_rect.height % n;
                let h = base_h + u16::from(idx + 1 == n) * rem_h;
                let y = slot_rect.y + idx * base_h;
                node_rects.push((
                    node_id.clone(),
                    LayoutRect { x: slot_rect.x, y, width: slot_rect.width, height: h },
                ));
                continue;
            }
            let base_w = slot_rect.width / n;
            let rem_w = slot_rect.width % n;
            let w = base_w + u16::from(idx + 1 == n) * rem_w;
            let x = slot_rect.x + idx * base_w;
            node_rects.push((
                node_id.clone(),
                LayoutRect { x, y: slot_rect.y, width: w, height: slot_rect.height },
            ));
        }

        Ok(LayoutOutput {
            node_rects,
            slot_rects: slots,
            active_node_per_slot,
            slot_nodes,
            unbound_nodes,
            hidden_nodes,
        })
    }

    /// Select layout specification following CAP full-override priority.
    fn select_spec(
        snapshot: &SemanticSnapshot,
        manifest: Option<&CapabilityManifest>,
    ) -> Result<LayoutSpec, LayoutError> {
        // 1. Snapshot overrides.
        if let Some(overrides) = &snapshot.layout_overrides() {
            if let Some(grid) = &overrides.grid {
                return Ok(LayoutSpec::Explicit(grid.clone()));
            }
        }
        // 2. Manifest layout hints.
        if let Some(m) = manifest {
            if let Some(hints) = &m.layout_hints {
                if let Some(grid) = &hints.grid {
                    return Ok(LayoutSpec::Explicit(grid.clone()));
                }
            }
        }
        // 3. Implicit heuristics.
        Ok(LayoutSpec::Implicit)
    }

    /// Build slot rectangles from a GridDefinition.
    ///
    /// **按声明顺序**排布（2026-12-06 修正）：旧实现先放 `FixedLines`/`Min` 行、再把 `Percentage`
    /// 行**追加在后面** ⇒ 声明里的第一行会跑到屏幕最下方（实测：五区布局里"侧栏+主区"整块被挤到
    /// 底部）。现在先按顺序算出每行高度，再按顺序累加 y；没有网格生产者时无人受影响（实测 0 个），
    /// 有生产者时"声明顺序 = 视觉顺序"才是可预测的。
    fn build_slots_from_grid(
        grid: &GridDefinition,
        width: u16,
        height: u16,
    ) -> Result<Vec<(String, LayoutRect)>, LayoutError> {
        let total_rows = grid.rows.len();
        if total_rows == 0 {
            return Err(LayoutError::InvalidGrid("Grid has no rows".into()));
        }

        // ① 先定高度：定长行先扣，剩余按 Percentage 归一分配
        let mut heights: Vec<u16> = vec![0; total_rows];
        let mut remaining = height as i32;
        let mut perc_idx: Vec<usize> = Vec::new();
        for (idx, row) in grid.rows.iter().enumerate() {
            match row.constraint {
                SlotConstraint::FixedLines(lines) => {
                    if remaining < lines as i32 {
                        return Err(LayoutError::NoSpace);
                    }
                    heights[idx] = lines;
                    remaining -= lines as i32;
                }
                SlotConstraint::Min(min) => {
                    if remaining < min as i32 {
                        return Err(LayoutError::NoSpace);
                    }
                    heights[idx] = min;
                    remaining -= min as i32;
                }
                SlotConstraint::Percentage(_) => perc_idx.push(idx),
            }
        }
        if !perc_idx.is_empty() {
            let total: f64 = perc_idx
                .iter()
                .map(|i| match grid.rows[*i].constraint {
                    SlotConstraint::Percentage(p) => p,
                    _ => 1.0,
                })
                .sum();
            let mut left = remaining.max(0) as u16;
            for (n, idx) in perc_idx.iter().enumerate() {
                let p = match grid.rows[*idx].constraint {
                    SlotConstraint::Percentage(p) => p,
                    _ => 1.0,
                };
                let h = if n + 1 == perc_idx.len() {
                    left
                } else {
                    (((remaining.max(0) as f64) * (p / total)) as u16).min(left)
                };
                heights[*idx] = h;
                left -= h;
            }
        }

        // ② 再按**声明顺序**累加 y，逐行做横向再分
        let mut out: Vec<(String, LayoutRect)> = Vec::with_capacity(total_rows + 2);
        let mut y = 0u16;
        for (idx, row) in grid.rows.iter().enumerate() {
            let h = heights[idx];
            let rect = LayoutRect { x: 0, y, width, height: h };
            y += h;
            if row.columns.is_empty() || width == 0 {
                out.push((row.id.clone(), rect));
                continue;
            }
            let total: f64 = row
                .columns
                .iter()
                .map(|c| match c.constraint {
                    SlotConstraint::Percentage(p) => p,
                    _ => 1.0,
                })
                .sum();
            let mut x = rect.x;
            let mut used = 0u16;
            for (i, col) in row.columns.iter().enumerate() {
                let w = if i + 1 == row.columns.len() {
                    width.saturating_sub(used)
                } else {
                    let p = match col.constraint {
                        SlotConstraint::Percentage(p) => p,
                        _ => 1.0,
                    };
                    (((width as f64) * (p / total)) as u16).min(width - used)
                };
                out.push((col.id.clone(), LayoutRect { x, y: rect.y, width: w, height: h }));
                x += w;
                used += w;
            }
        }
        Ok(out)
    }

    /// Build implicit slots based on node types (fallback).
    /// Uses 100% configurable metrics instead of hardcoded numbers.
    fn build_implicit_slots(
        nodes: &[cellrix_protocol::SemanticNode],
        width: u16,
        height: u16,
        config: &LayoutConfig,
    ) -> Vec<(String, LayoutRect)> {
        let mut has_sidebar = false;
        let mut has_main = false;
        let mut has_bottom = false;
        for node in nodes {
            match node.node_type() {
                NodeType::StateTree | NodeType::Metrics => has_sidebar = true,
                NodeType::TextPanel | NodeType::CodeDiff | NodeType::TagStrip | NodeType::Unknown => has_main = true,
                NodeType::ActionButton | NodeType::ProgressBar => has_bottom = true,
            }
        }

        // An input panel (needs_input action button) needs more rows than a
        // plain button bar: conversation record + input + status. Detect it
        // from the tree, pick the config-driven height (zero hardcoding).
        let has_input_panel = nodes.iter().any(|n| {
            *n.node_type() == NodeType::ActionButton
                && n.content().get("needs_input").and_then(|v| v.as_bool()).unwrap_or(false)
        });
        let bottom_height = if has_bottom {
            if has_input_panel { config.input_bar_height } else { config.bottom_bar_height }
        } else {
            0
        };
        let remaining_height = height.saturating_sub(bottom_height);

        let mut slots = Vec::new();
        if has_sidebar && has_main {
            let sidebar_width = (width as f64 * config.sidebar_width_ratio) as u16;
            let main_width = width - sidebar_width;
            slots.push((config.default_slot_ids.sidebar.clone(), LayoutRect { x: 0, y: 0, width: sidebar_width, height: remaining_height }));
            slots.push((config.default_slot_ids.main.clone(), LayoutRect { x: sidebar_width, y: 0, width: main_width, height: remaining_height }));
        } else if has_sidebar {
            slots.push((config.default_slot_ids.sidebar.clone(), LayoutRect { x: 0, y: 0, width, height: remaining_height }));
        } else if has_main {
            slots.push((config.default_slot_ids.main.clone(), LayoutRect { x: 0, y: 0, width, height: remaining_height }));
        }
        if has_bottom {
            slots.push((config.default_slot_ids.bottom.clone(), LayoutRect { x: 0, y: remaining_height, width, height: bottom_height }));
        }
        slots
    }

    /// Assign every node to a slot ID.
    /// Employs clean registry namespacing to prevent magic strings.
    fn assign_nodes_to_slots(
        nodes: &[cellrix_protocol::SemanticNode],
        slots: &[(String, LayoutRect)],
        config: &LayoutConfig,
    ) -> (HashMap<String, String>, Vec<String>) {
        let mut map = HashMap::new();
        let mut unbound: Vec<String> = Vec::new();
        for node in nodes {
            if let Some(ref binding) = node.slot_binding() {
                if slots.iter().any(|(id, _)| id == binding) {
                    map.insert(node.id().to_string(), binding.to_string());
                    continue;
                }
                // 绑定了但槽位不存在：**记名**，然后照旧回落（行为不变，可见性变了）
                unbound.push(node.id().to_string());
            }
            let slot_id = match node.node_type() {
                NodeType::StateTree | NodeType::Metrics => &config.default_slot_ids.sidebar,
                NodeType::TextPanel | NodeType::CodeDiff | NodeType::TagStrip | NodeType::Unknown => &config.default_slot_ids.main,
                NodeType::ActionButton | NodeType::ProgressBar => &config.default_slot_ids.bottom,
            };
            if slots.iter().any(|(id, _)| id == slot_id.as_str()) {
                map.insert(node.id().to_string(), slot_id.to_string());
            } else if let Some(first) = slots.first() {
                map.insert(node.id().to_string(), first.0.clone());
            }
        }
        (map, unbound)
    }
}

impl Default for LayoutEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cellrix_protocol::{SemanticSnapshot, SemanticNode, NodeType};

    fn snap(nodes: Vec<SemanticNode>) -> SemanticSnapshot {
        let mut s = SemanticSnapshot::new(1, "ok".into());
        cellrix_protocol::IntentApplier::set_semantic_tree(&mut s, nodes);
        s
    }

    fn node(id: &str, ty: NodeType, needs_input: bool) -> SemanticNode {
        cellrix_protocol::IntentApplier::node(
            id,
            ty,
            id,
            if needs_input {
                serde_json::json!({ "needs_input": true, "action_id": "send_message" })
            } else {
                serde_json::json!({})
            },
        )
    }

    #[test]
    fn needs_input_action_button_gets_taller_bottom_slot() {
        let snapshot = snap(vec![
            node("tree", NodeType::StateTree, false),
            node("msg", NodeType::ActionButton, true),
        ]);
        let mut engine = LayoutEngine::new();
        let out = engine
            .compute(&LayoutRequest {
                snapshot,
                manifest: None,
                terminal_width: 100,
                terminal_height: 30,
                zen_focus_node_id: None,
                active_overrides: Default::default(),
                config: LayoutConfig::default(),
            })
            .unwrap();
        let bottom = out
            .slot_nodes
            .iter()
            .find(|(id, _)| id.as_str() == "bottom")
            .map(|(_, v)| v)
            .unwrap();
        assert!(bottom.contains(&"msg".to_string()));
        // bottom slot must be the input_bar_height (taller than the button bar)
        let rect = out
            .node_rects
            .iter()
            .find(|(id, _)| id.as_str() == "msg")
            .map(|(_, r)| r)
            .unwrap();
        assert_eq!(rect.height, LayoutConfig::default().input_bar_height);
        assert!(rect.height > LayoutConfig::default().bottom_bar_height);
    }

    #[test]
    fn plain_action_button_keeps_short_bottom_slot() {
        let snapshot = snap(vec![
            node("tree", NodeType::StateTree, false),
            node("act", NodeType::ActionButton, false),
        ]);
        let mut engine = LayoutEngine::new();
        let out = engine
            .compute(&LayoutRequest {
                snapshot,
                manifest: None,
                terminal_width: 100,
                terminal_height: 30,
                zen_focus_node_id: None,
                active_overrides: Default::default(),
                config: LayoutConfig::default(),
            })
            .unwrap();
        let rect = out
            .node_rects
            .iter()
            .find(|(id, _)| id.as_str() == "act")
            .map(|(_, r)| r)
            .unwrap();
        assert_eq!(rect.height, LayoutConfig::default().bottom_bar_height);
    }

    /* 2026-12-03 授权 · 格 2 案 (b)：**几何投影的确定性**用既有 `compute_layout` 补判据。
     *
     * 逐字边界：这里判的是**布局引擎的矩形**（`node_rects` / `active_node_per_slot`），
     * **不是** CPPC 的「几何投影层」—— 后者还含材质、降级策略、帧率语义，属展示层重建（F1 冻结）。
     * 两者不得互相顶替：本判据能红，只证明"同一份状态两次算出同样的矩形"。 */
    fn det_req(width: u16, height: u16) -> LayoutRequest {
        let mut snap = cellrix_protocol::IntentApplier::snapshot("det");
        /* 20 个节点（名字逆序排列）：`HashMap` 的随机序撞上"刚好有序"的概率约 1/20!，
         * 所以次序判据在变异下会稳定红，而不是偶尔绿。 */
        let mut ids: Vec<String> = (1..=20).map(|i| format!("n{i:02}")).collect();
        ids.reverse();
        for (k, id) in ids.iter().enumerate() {
            let t = match k % 3 {
                0 => NodeType::StateTree,
                1 => NodeType::TextPanel,
                _ => NodeType::ActionButton,
            };
            cellrix_protocol::IntentApplier::push_node(
                &mut snap,
                cellrix_protocol::IntentApplier::node(id, t, id, serde_json::json!({"label": id})),
            );
        }
        LayoutRequest {
            snapshot: snap,
            manifest: None,
            terminal_width: width,
            terminal_height: height,
            zen_focus_node_id: None,
            active_overrides: HashMap::new(),
            config: LayoutConfig::default(),
        }
    }

    /* 次序轴单列：内容相等由下面两条判据管，**次序**由这一条管 —— 否则"随机序"会被排序喂绿。 */
    #[test]
    fn node_rects_are_ordered_by_node_id() {
        let out = LayoutEngine::new().compute(&det_req(120, 40)).expect("layout");
        let ids: Vec<&String> = out.node_rects.iter().map(|(id, _)| id).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids, sorted, "node_rects 必须按 node_id 字典序（不再是 HashMap 遍历序）");
    }

    #[test]
    fn layout_rects_are_deterministic_for_the_same_state() {
        let a = LayoutEngine::new().compute(&det_req(120, 40)).expect("layout");
        let b = LayoutEngine::new().compute(&det_req(120, 40)).expect("layout");
        let mut ra = a.node_rects.clone();
        let mut rb = b.node_rects.clone();
        ra.sort_by(|x, y| x.0.cmp(&y.0));
        rb.sort_by(|x, y| x.0.cmp(&y.0));
        assert_eq!(ra, rb, "同一份状态两次必须给出同样的矩形");
        // 槽位选择（此前是 HashMap 序）也必须同值
        let mut sa: Vec<_> = a.active_node_per_slot.iter().collect();
        let mut sb: Vec<_> = b.active_node_per_slot.iter().collect();
        sa.sort();
        sb.sort();
        assert_eq!(sa, sb, "active node per slot 必须确定");
    }

    #[test]
    fn a_perturbed_state_moves_at_least_one_rect() {
        let a = LayoutEngine::new().compute(&det_req(120, 40)).expect("layout");
        let b = LayoutEngine::new().compute(&det_req(80, 24)).expect("layout");
        let mut ra = a.node_rects.clone();
        let mut rb = b.node_rects.clone();
        ra.sort_by(|x, y| x.0.cmp(&y.0));
        rb.sort_by(|x, y| x.0.cmp(&y.0));
        assert_ne!(ra, rb, "换了终端的宽高，矩形必须变（排序后比较，避免随机序喂绿）");
    }
}

    /* 件己续·格 3 判据①：同 slot 两节点必须各有**独立**框几何（此前共享同一 rect） */
    #[test]
    fn nodes_in_one_slot_get_distinct_rects() {
        let mut snap = cellrix_protocol::IntentApplier::snapshot("boxes");
        for id in ["boxA-node", "boxB-node"] {
            cellrix_protocol::IntentApplier::push_node(
                &mut snap,
                cellrix_protocol::IntentApplier::node(
                    id,
                    NodeType::TextPanel,
                    id,
                    serde_json::json!({"text": format!("content-of-{id}")}),
                ),
            );
        }
        let out = LayoutEngine::new()
            .compute(&LayoutRequest {
                snapshot: snap,
                manifest: None,
                terminal_width: 81,
                terminal_height: 24,
                zen_focus_node_id: None,
                active_overrides: HashMap::new(),
                config: LayoutConfig::default(),
            })
            .expect("layout");
        let a = out.node_rects.iter().find(|(id, _)| id == "boxA-node").map(|(_, r)| *r);
        let b = out.node_rects.iter().find(|(id, _)| id == "boxB-node").map(|(_, r)| *r);
        let (a, b) = (a.expect("A 有 rect"), b.expect("B 有 rect"));
        assert_ne!(a, b, "同 slot 两节点不得共享同一矩形：{a:?} == {b:?}");
        /* 同行并排（件庚纠偏后的真判据）：同 y、同 height、x 不同且不重叠、宽度守恒。
         * 这里刻意不写任何含「左边等于自身」的表达式 —— 那种等式恒真、测不到东西。 */
        assert_eq!(a.y, b.y, "必须真的同行（同 y）：{a:?} vs {b:?}");
        assert_eq!(a.height, b.height, "同行必须同高：{a:?} vs {b:?}");
        assert_ne!(a.x, b.x, "左右并排 ⇒ x 必须不同");
        assert!(a.x + a.width <= b.x, "两块不得重叠：{a:?} vs {b:?}");
        let slot = out
            .slot_rects
            .iter()
            .find(|(_, r)| r.y == a.y && r.x == a.x)
            .map(|(_, r)| *r)
            .expect("必须能找回它所属的 slot rect");
        assert_eq!(a.x, slot.x, "首块左边界 == slot 左边界");
        assert_eq!(b.x + b.width, slot.x + slot.width, "末块右边界 == slot 右边界（宽度守恒）");
    }

    /* 框选：只取命中框自己的内容，不把同行其它框卷进来 */
    #[test]
    fn box_selection_takes_only_the_hit_box() {
        use crate::mouse_selector::MouseSelector;
        let mut snap = cellrix_protocol::IntentApplier::snapshot("boxes");
        for id in ["boxA-node", "boxB-node"] {
            cellrix_protocol::IntentApplier::push_node(
                &mut snap,
                cellrix_protocol::IntentApplier::node(
                    id,
                    NodeType::TextPanel,
                    id,
                    serde_json::json!(format!("content-of-{id}")),
                ),
            );
        }
        let out = LayoutEngine::new()
            .compute(&LayoutRequest {
                snapshot: snap.clone(),
                manifest: None,
                terminal_width: 80,
                terminal_height: 24,
                zen_focus_node_id: None,
                active_overrides: HashMap::new(),
                config: LayoutConfig::default(),
            })
            .expect("layout");
        let b_rect = out.node_rects.iter().find(|(id, _)| id == "boxB-node").map(|(_, r)| *r).unwrap();
        let (id, text) = MouseSelector::select_box(
            b_rect.x + 1,
            b_rect.y + 1,
            &out.node_rects,
            snap.semantic_tree(),
        )
        .expect("命中 boxB");
        assert_eq!(id, "boxB-node", "框 id 必须可指认");
        assert!(text.contains("content-of-boxB-node"), "{text}");
        assert!(!text.contains("boxA-node"), "不得把同行另一框内容卷进来：{text}");
    }
