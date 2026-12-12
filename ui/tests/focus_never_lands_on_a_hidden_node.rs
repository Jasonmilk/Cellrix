//! **焦点不得落在"本帧不会出现"的节点上**（2026-12-11 · 真链读数带出来的缝）。
//!
//! 现场读数（不需要活链，`ANAPHASE_ENDPOINT` 指向关着的端口即可）：
//! ```
//! === Layout ===            ← 本帧只画了 3 个节点
//!   chat_1 / history / tree_1
//! Focus: guarded_1           ← 而焦点名叫 guarded_1（被 `when` 挡下、本帧不可见）
//! ```
//! `guarded_1` 是"降级时才出现"的**面板**（`when degraded > 0`，而 `degraded = 0`）。
//! 焦点落在它身上 ⇒ 屏上看不到焦点框、`Enter` 派发到不存在的落点、`Tab` 从看不见的位置开始走。
//!
//! 修法：候选集与"可激活兜底"都用**布局用的同一个条件函数**（`cellrix_layout::holds`）过滤，
//! 不另写一份条件求值——条件若有两个实现，早晚分叉。
//!
//! 判据（**两处过滤各有一条能杀它的用例**，2026-12-11 第一次写时只有一处，另一处变异因此报绿）：
//! 1. 条件不成立的**面板**不得拿到焦点（无 ActionButton 兜底可救 ⇒ 只有候选集过滤能救）；
//! 2. 条件不成立的**按钮**不得被当成可激活兜底（两个按钮时只有这条过滤能救）；
//! 3. 条件成立 ⇒ 它**可以**拿焦点（证明不是"带 when 的节点一律排除"）；
//! 4. 没有 `when` ⇒ 行为不变；
//! 5. 读数（`cli snapshot`）与 TUI 同源（结构判据）。

use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};
use cellrix_ui::app::state::AppState;
use cellrix_ui::app::writers;

/// 往快照里注入 `metrics`（协议没有公开 setter ⇒ 走 wire 往返，与 `live-agent` 的夹具同法）。
fn with_metrics(snap: &SemanticSnapshot, metrics: serde_json::Value) -> SemanticSnapshot {
    let mut v = serde_json::to_value(snap).expect("serialize");
    v["metrics"] = metrics;
    serde_json::from_value(v).expect("deserialize")
}

fn guarded_node(id: &str, ty: NodeType) -> cellrix_protocol::SemanticNode {
    IntentApplier::node(
        id,
        ty,
        "降级时才出现",
        serde_json::json!({
            "text": "只降级",
            "action_id": "degraded_only",
            "when": { "field": "degraded", "op": ">", "value": 0 }
        }),
    )
}

/// **两个面板**（条件面板在前，普通面板在后，**没有按钮**）——
/// 这样"可激活兜底"帮不上忙，只有候选集过滤能决定结果。
fn two_panels() -> SemanticSnapshot {
    let mut snap = IntentApplier::snapshot("ready");
    let g = guarded_node("guarded_panel", NodeType::TextPanel);
    let p = IntentApplier::node("plain_panel", NodeType::TextPanel, "普通面板", serde_json::json!({ "text": "总是" }));
    IntentApplier::push_node(&mut snap, g);
    IntentApplier::push_node(&mut snap, p);
    snap
}

/// **两个按钮**（条件按钮在前）——只用来杀"可激活兜底没滤条件"这条变异。
fn two_buttons() -> SemanticSnapshot {
    let mut snap = IntentApplier::snapshot("ready");
    let g = guarded_node("guarded_button", NodeType::ActionButton);
    let p = IntentApplier::node(
        "plain_button",
        NodeType::ActionButton,
        "普通按钮",
        serde_json::json!({ "text": "总是", "action_id": "always" }),
    );
    IntentApplier::push_node(&mut snap, g);
    IntentApplier::push_node(&mut snap, p);
    snap
}

fn focus_after(snap: &SemanticSnapshot) -> Option<String> {
    let mut state = AppState::new("test-agent".to_string());
    writers::apply_snapshot_focus(&mut state, snap);
    state.focus_manager().current_focus()
}

#[test]
fn the_focus_does_not_stay_on_a_panel_whose_condition_is_false() {
    let snap = with_metrics(&two_panels(), serde_json::json!({ "degraded": 0 }));
    let focused = focus_after(&snap);
    assert_eq!(
        focused.as_deref(),
        Some("plain_panel"),
        "条件不成立的面板仍在树里，但**不得**拿到焦点：实得 {focused:?}"
    );
}

#[test]
fn a_hidden_button_is_not_used_as_the_activatable_fallback() {
    let snap = with_metrics(&two_buttons(), serde_json::json!({ "degraded": 0 }));
    let focused = focus_after(&snap);
    assert_eq!(
        focused.as_deref(),
        Some("plain_button"),
        "可激活兜底必须跳过条件不成立的按钮：实得 {focused:?}"
    );
}

/// 反向：条件成立 ⇒ 它**可以**拿焦点（否则就成了"带 when 一律排除"）。
#[test]
fn a_node_whose_condition_holds_is_still_a_candidate() {
    let snap = with_metrics(&two_panels(), serde_json::json!({ "degraded": 1 }));
    let focused = focus_after(&snap);
    assert_eq!(
        focused.as_deref(),
        Some("guarded_panel"),
        "条件成立时它就是第一个可聚焦节点，必须可以拿到焦点：实得 {focused:?}"
    );

    let btn = with_metrics(&two_buttons(), serde_json::json!({ "degraded": 1 }));
    assert_eq!(focus_after(&btn).as_deref(), Some("guarded_button"), "按钮同理");
}

/// 没有 `when` ⇒ 行为不变：仍是第一个可聚焦节点。
#[test]
fn without_a_condition_the_first_focusable_still_wins() {
    let mut snap = IntentApplier::snapshot("ready");
    let a = IntentApplier::node("a", NodeType::TextPanel, "A", serde_json::json!({ "text": "a" }));
    let b = IntentApplier::node("b", NodeType::TextPanel, "B", serde_json::json!({ "text": "b" }));
    IntentApplier::push_node(&mut snap, a);
    IntentApplier::push_node(&mut snap, b);
    assert_eq!(focus_after(&snap).as_deref(), Some("a"), "无条件的默认行为不得被这次改动带偏");
}

/// **读数与 TUI 必须同源**（否则"读到的就是另一个量"——本轮就是这么发现问题的）。
#[test]
fn the_readout_and_the_tui_share_one_focus_decision() {
    let cli = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../cli/src/main.rs"))
        .expect("read cli/src/main.rs");
    assert!(cli.contains("focus_decision"), "读数必须用与 TUI 同一个决议函数");
    assert!(
        !cli.contains("semantic_tree().iter().map(|n| n.id().to_string())"),
        "读数不得自己拼候选集（那会绕过「本帧会出现」这条过滤）"
    );
}

/* ── 「条件已死」与「隐藏」必须分开报（2026-12-11） ──
 *
 * `holds` 对"字段缺失"保守返回不成立（宁可少画一个）。方向没错，但副作用是：
 * "条件暂时不成立" 与 "字段名写错 / 上游改名" 在屏上**完全一样**——面板永远不在，且没人说为什么。
 * 这与"跳过必须被计数"同族。判据：
 * - 字段在、条件不成立 ⇒ 隐藏（正常，不进 dead）；
 * - 字段不在 ⇒ 条件已死（进 dead，状态栏 `[when:N dead]`）。
 */
#[test]
fn a_condition_on_a_missing_metric_is_reported_as_dead() {
    use cellrix_ui::app::{dead_condition_marker, dead_conditions};
    let mut snap = IntentApplier::snapshot("ready");
    let dead = IntentApplier::node(
        "dead_panel",
        NodeType::TextPanel,
        "上游改名了",
        serde_json::json!({ "text": "x", "when": { "field": "ecosystem_dowm", "op": ">", "value": 0 } }),
    );
    let alive = IntentApplier::node(
        "alive_panel",
        NodeType::TextPanel,
        "字段在、只是不成立",
        serde_json::json!({ "text": "y", "when": { "field": "degraded", "op": ">", "value": 0 } }),
    );
    IntentApplier::push_node(&mut snap, dead);
    IntentApplier::push_node(&mut snap, alive);
    let snap = with_metrics(&snap, serde_json::json!({ "degraded": 0 }));

    let dead = dead_conditions(&snap);
    assert_eq!(
        dead,
        vec![("dead_panel".to_string(), "ecosystem_dowm".to_string())],
        "只有「字段不存在」那条算死条件，且要带出**哪个字段**"
    );
    assert_eq!(
        dead_condition_marker(&dead).as_deref(),
        Some("[when:1 dead(ecosystem_dowm)] "),
        "死条件的标记必须带字段名（否则修复时还得自己找）"
    );
}

/// 反向：字段都在 ⇒ 不报死条件（否则这个标记会把"暂时不出现"也叫成病）。
#[test]
fn a_condition_that_is_merely_false_is_not_dead() {
    use cellrix_ui::app::{dead_condition_marker, dead_conditions};
    let snap = with_metrics(&two_panels(), serde_json::json!({ "degraded": 0 }));
    assert!(dead_conditions(&snap).is_empty(), "字段在 ⇒ 不是死条件（它只是没成立）");
    assert_eq!(dead_condition_marker(&[]), None, "0 条 ⇒ 不画标记");
}

/// **多条死条件**：计数如实，名字只带第一个（状态栏不是日志），顺序取树序（确定性）。
#[test]
fn several_dead_conditions_report_the_count_and_name_the_first() {
    use cellrix_ui::app::{dead_condition_marker, dead_conditions};
    let mut snap = IntentApplier::snapshot("ready");
    for (id, field) in [("p1", "gone_one"), ("p2", "gone_two")] {
        let n = IntentApplier::node(
            id,
            NodeType::TextPanel,
            "x",
            serde_json::json!({ "text": "x", "when": { "field": field, "op": ">", "value": 0 } }),
        );
        IntentApplier::push_node(&mut snap, n);
    }
    let snap = with_metrics(&snap, serde_json::json!({}));
    let dead = dead_conditions(&snap);
    assert_eq!(dead.len(), 2, "两条都要数到");
    assert_eq!(
        dead_condition_marker(&dead).as_deref(),
        Some("[when:2 dead(gone_one)] "),
        "计数 2、名字取树序第一个（不许挑、不许省掉计数）"
    );
}

/* ── 两个标记不许说同一个节点（2026-12-11） ──
 *
 * `holds` 对字段缺失返回不成立 ⇒ 死条件节点**同时**进 `hidden_nodes` 与 `dead_conditions`。
 * 不分区的话状态栏会同时说 `[nodes:hidden 1]` 和 `[when:1 dead(f)]`——两句都在说同一个面板，
 * 读者算不出"到底几个面没出现"。
 */
#[test]
fn the_two_markers_never_count_the_same_node() {
    use cellrix_ui::app::{condition_partition, dead_conditions, dead_condition_marker, hidden_marker};

    let mut snap = IntentApplier::snapshot("ready");
    /* ① 条件已死（字段不存在）· ② 条件正常不成立（字段在，值为 0） */
    let dead_node = IntentApplier::node(
        "dead_panel",
        NodeType::TextPanel,
        "x",
        serde_json::json!({ "text": "x", "when": { "field": "gone_field", "op": ">", "value": 0 } }),
    );
    let alive_node = IntentApplier::node(
        "alive_panel",
        NodeType::TextPanel,
        "y",
        serde_json::json!({ "text": "y", "when": { "field": "degraded", "op": ">", "value": 0 } }),
    );
    IntentApplier::push_node(&mut snap, dead_node);
    IntentApplier::push_node(&mut snap, alive_node);
    let snap = with_metrics(&snap, serde_json::json!({ "degraded": 0 }));

    let dead = dead_conditions(&snap);
    /* 布局会把两条都判为"不成立" ⇒ `hidden_nodes` 里两条都在（这是事实，不改）。 */
    let hidden = vec!["dead_panel".to_string(), "alive_panel".to_string()];
    let (alive_hidden, dead_n) = condition_partition(&hidden, &dead);

    assert_eq!(dead_n, 1, "死条件 1 条");
    assert_eq!(alive_hidden, 1, "正常隐藏 1 条（不得把死条件再数一遍）");
    assert_eq!(
        alive_hidden + dead_n,
        hidden.len(),
        "两者之和必须等于本帧没出现的条件节点（可对账：不许漏、不许重）"
    );
    assert_eq!(hidden_marker(alive_hidden).as_deref(), Some("[nodes:hidden 1] "));
    assert_eq!(dead_condition_marker(&dead).as_deref(), Some("[when:1 dead(gone_field)] "));

    /* 边界：全是死条件 ⇒ 正常隐藏的标记**不出现**（不画 `[nodes:hidden 0]`）。 */
    let only_dead = vec!["dead_panel".to_string()];
    let (h0, d0) = condition_partition(&only_dead, &dead);
    assert_eq!((h0, d0), (0, 1));
    assert_eq!(hidden_marker(h0), None, "0 条不画标记");

    /* 边界：没有死条件 ⇒ 全部算正常隐藏。 */
    let (h1, d1) = condition_partition(&only_dead, &[]);
    assert_eq!((h1, d1), (1, 0));
}
