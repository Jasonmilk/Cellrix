// layout/src/focus_manager.rs
use cellrix_protocol::{SemanticSnapshot, NodeType};

pub struct FocusManager {
    pub nodes: Vec<String>,
    pub active_focus_id: Option<String>,
}

impl FocusManager {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            active_focus_id: None,
        }
    }

    pub fn current_focus(&self) -> Option<String> {
        self.active_focus_id.clone()
    }

    /// 零泛型、纯混凝土类型入参，100% 兼容 WASM，零推导二义性
    pub fn rebuild(&mut self, node_ids: Vec<String>, default_focus: Option<&str>) {
        self.nodes = node_ids;
        let target = default_focus.map(|s| s.to_string());

        if let Some(ref curr) = self.active_focus_id {
            if !self.nodes.contains(curr) {
                self.active_focus_id = target.or_else(|| self.nodes.first().cloned());
            }
        } else {
            self.active_focus_id = target.or_else(|| self.nodes.first().cloned());
        }
    }

    pub fn is_focused(&self, node_id: &str) -> bool {
        self.active_focus_id.as_deref() == Some(node_id)
    }

    pub fn focus_next(&mut self) -> Option<String> {
        self.next()
    }

    pub fn extract_focusable_node_ids(&self, snapshot: &SemanticSnapshot) -> Vec<String> {
        snapshot.semantic_tree()
            .iter()
            .filter(|node| *node.node_type() == NodeType::ActionButton)
            .map(|node| node.id().to_string())
            .collect()
    }

    pub fn next(&mut self) -> Option<String> {
        if self.nodes.is_empty() {
            self.active_focus_id = None;
            return None;
        }

        let next_id = match &self.active_focus_id {
            Some(curr) => {
                if let Some(pos) = self.nodes.iter().position(|id| id == curr) {
                    let next_idx = (pos + 1) % self.nodes.len();
                    self.nodes[next_idx].clone()
                } else {
                    self.nodes[0].clone()
                }
            }
            None => self.nodes[0].clone(),
        };

        self.active_focus_id = Some(next_id.clone());
        Some(next_id)
    }

    pub fn prev(&mut self) -> Option<String> {
        if self.nodes.is_empty() {
            self.active_focus_id = None;
            return None;
        }

        let prev_id = match &self.active_focus_id {
            Some(curr) => {
                if let Some(pos) = self.nodes.iter().position(|id| id == curr) {
                    let prev_idx = if pos == 0 { self.nodes.len() - 1 } else { pos - 1 };
                    self.nodes[prev_idx].clone()
                } else {
                    self.nodes[0].clone()
                }
            }
            None => self.nodes[self.nodes.len() - 1].clone(),
        };

        self.active_focus_id = Some(prev_id.clone());
        Some(prev_id)
    }
}

impl Default for FocusManager {
    fn default() -> Self {
        Self::new()
    }
}

/// 焦点目标决议 —— **唯一决策点**（2026-12-03 · 焦点契约补缝）。
///
/// 优先级（冲突时先听上面）：
///   1. 人的显式选择（Tab / Shift+Tab / 鼠标点击后置位）
///   2. agent 在 `SemanticSnapshot.active_focus` 里声明的推荐焦点
///   3. 首个可激活节点（ActionButton），保证 Enter 有可派发目标
///   4. 首个可聚焦节点（兜底，不高于可激活节点）
///
/// 值域硬约束：任何不在 `focusable` 里的候选一律忽略 —— `active_focus` 是
/// hash 域内字段（`docs/hash-domain.md:12`），值必须是**可寻址节点 id**；
/// 写状态串（如 `"partner"`）不能被当成焦点，也不能让门静默失明。
///
/// 纯函数：无 PTY、无 async、无时钟、无 I/O，可在 `cellrix-layout` 单测里直接验。
pub fn resolve_focus(
    focusable: &[String],
    activatable_first: Option<&str>,
    user_focus: Option<&str>,
    recommended: Option<&str>,
) -> Option<String> {
    let valid = |candidate: Option<&str>| -> Option<String> {
        candidate
            .filter(|id| focusable.iter().any(|n| n.as_str() == *id))
            .map(|s| s.to_string())
    };
    if let Some(id) = valid(user_focus) {
        return Some(id);
    }
    if let Some(id) = valid(recommended) {
        return Some(id);
    }
    if let Some(id) = valid(activatable_first) {
        return Some(id);
    }
    focusable.first().cloned()
}

#[cfg(test)]
mod resolve_tests {
    use super::resolve_focus;

    /// 与 anaphase `src/ci144/mod.rs:273-345` 同形状：
    /// StateTree / TextPanel 在前，ActionButton 在后。
    fn ids() -> Vec<String> {
        vec![
            "cognitive-loop".into(),
            "status".into(),
            "send-message".into(),
            "confirm-action".into(),
        ]
    }

    #[test]
    fn agent_recommendation_wins_on_first_frame() {
        assert_eq!(
            resolve_focus(&ids(), Some("send-message"), None, Some("confirm-action")),
            Some("confirm-action".into())
        );
    }

    #[test]
    fn human_choice_is_not_stolen_by_the_next_frame() {
        assert_eq!(
            resolve_focus(&ids(), Some("send-message"), Some("status"), Some("confirm-action")),
            Some("status".into())
        );
    }

    #[test]
    fn a_status_string_is_not_a_focus_id() {
        // 格 A 之前 `active_focus = Some(state_str)` 的回归反样本。
        assert_eq!(
            resolve_focus(&ids(), Some("send-message"), None, Some("partner")),
            Some("send-message".into())
        );
    }

    #[test]
    fn without_a_recommendation_the_first_activatable_wins() {
        assert_eq!(
            resolve_focus(&ids(), Some("send-message"), None, None),
            Some("send-message".into())
        );
    }

    #[test]
    fn empty_tree_resolves_to_none() {
        assert_eq!(resolve_focus(&[], None, None, Some("confirm-action")), None);
    }
}
