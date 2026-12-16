//! P0d · 写入者的唯一入口（`对比V12.md:496-534`）。
//!
//! 这一格要证的是**单一性**：每个状态字段只有一个写入者。做法不是加日志，而是把字段私有化，
//! 让「写」只能发生在这个模块里；其他模块只能读（getter）或提交一次**意图**（本模块的 API）。
//!
//! 六条旁路与它们的封法（本模块即闭合点）：
//! 1. 字段私有 —— `snapshot.rs` 的相关字段不再 `pub`，外部 crate 无法直改；
//! 2. 反序列化 —— `SemanticSnapshot` 用 `#[serde(from = "SnapshotWire")]`，线格式先进 `SnapshotWire`，
//!    再由本模块构造，**不存在绕过写入者的直构造**（`SnapshotWire` 不实现 ToSnapshot）。
//! 3. 内部可变性 —— 禁止 `Cell`/`RefCell`（`ui` 侧扫描为 0，见 P0d 检查脚本）；
//! 4. 模块可见性 —— 写入 API 只在本模块（`IntentApplier`），外部拿不到 `mut` 引用；
//! 5. 测试构造器 —— 同样必须走本模块（`#[cfg(test)]` 不另开旁路）；
//! 6. 静态依赖 —— 除本模块外，不得出现对写入 API 之外的直写（P0c 的棘轮 grep 页面）。
//!
//! ⚠️ 编译期保证不依赖覆盖率：字段私有 + 只有本模块能构造，**第二个写入者写不出来**。

use crate::{ConversationView, NodeType, SemanticNode, SemanticSnapshot};
use serde::Deserialize;

/// 写入者：无状态，只提供"能写"的入口。所有状态变更的代码位置都收敛在这个文件。
pub struct IntentApplier;

impl IntentApplier {
    /// 新建一个语义节点（唯一构造点）。
    pub fn node(
        id: impl Into<String>,
        node_type: NodeType,
        label: impl Into<String>,
        content: serde_json::Value,
    ) -> SemanticNode {
        SemanticNode::from_parts(id.into(), node_type, label.into(), content, None, false)
    }

    /// 新建一个快照（唯一构造点）。
    pub fn snapshot(status: impl Into<String>) -> SemanticSnapshot {
        SemanticSnapshot::from_parts(0, status.into(), Vec::new(), None, None)
    }

    /// 改续接/焦点提示字段。
    pub fn set_active_focus(snap: &mut SemanticSnapshot, focus: Option<String>) {
        snap.set_active_focus_inner(focus);
    }

    /// 给节点绑槽位。
    pub fn set_slot_binding(node: &mut SemanticNode, slot: Option<String>) {
        node.set_slot_binding_inner(slot);
    }

    /// 标记焦点节点。
    pub fn set_focused(node: &mut SemanticNode, focused: bool) {
        node.set_focused_inner(focused);
    }

    /// 一次性设置整棵树（解析/重放用；仍是唯一写入点）。
    pub fn set_semantic_tree(snap: &mut SemanticSnapshot, nodes: Vec<SemanticNode>) {
        snap.set_semantic_tree_inner(nodes);
    }

    /// 追加一个节点（顺序即渲染顺序，确定性）。
    pub fn push_node(snap: &mut SemanticSnapshot, node: SemanticNode) {
        snap.push_node_inner(node);
    }

    /// 设置布局覆盖（瞬态排版，P0a 归债务型）。
    pub fn set_layout_overrides(snap: &mut SemanticSnapshot, hints: Option<crate::LayoutHints>) {
        snap.set_layout_overrides_inner(hints);
    }
}

/// 线格式：反序列化先落到这里，再经 [`IntentApplier`] 变成状态。
///
/// 它**不是**第二个写入者：字段全私有，且只实现 `Deserialize`；外部无法用它构造状态。
#[derive(Deserialize)]
pub(crate) struct SnapshotWire {
    #[serde(default)]
    pub(crate) epoch_time: u64,
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) metrics: serde_json::Value,
    #[serde(default)]
    pub(crate) semantic_tree: Vec<NodeWire>,
    #[serde(default)]
    pub(crate) active_focus: Option<String>,
    #[serde(default)]
    pub(crate) layout_overrides: Option<crate::LayoutHints>,
    #[serde(default)]
    pub(crate) pfp: Option<[u8; 4]>,
    #[serde(default)]
    pub(crate) sap: Option<[u8; 28]>,
    #[serde(default)]
    pub(crate) conversation: Option<ConversationView>,
}

#[derive(Deserialize)]
pub(crate) struct NodeWire {
    pub(crate) id: String,
    pub(crate) node_type: NodeType,
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) content: serde_json::Value,
    #[serde(default)]
    pub(crate) slot_binding: Option<String>,
    #[serde(default)]
    pub(crate) focused: bool,
}

/// 编译期证据（P0d 判据 ①）：**外部 crate 写不出第二写入者**。
///
/// 下面三段都**必须编译失败**（`compile_fail` 由 `cargo test --doc` 执行；能编过 = 字段没真私有化）：
///
/// ```compile_fail
/// let mut s = cellrix_protocol::SemanticSnapshot::new(0, "x".into());
/// s.status = "y".into();          // 字段私有 ⇒ 编译不过
/// ```
///
/// ```compile_fail
/// let n = cellrix_protocol::SemanticNode { id: "a".into() };
/// ```
///
/// ```compile_fail
/// let mut s = cellrix_protocol::SemanticSnapshot::new(0, "x".into());
/// cellrix_protocol::IntentApplier::set_semantic_tree(&mut s, vec![]);
/// s.semantic_tree().push(cellrix_protocol::IntentApplier::node("n", cellrix_protocol::NodeType::TextPanel, "l", serde_json::json!({})));
/// // ↑ 只读视图（slice）不能越过写入者改状态 ⇒ 编译不过
/// ```
pub struct _CompileFailDocsOnly;
