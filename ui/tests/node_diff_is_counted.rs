//! **节点出现/消失必须被计数**（2026-12-09）。
//!
//! 缺口的形状：视图层原来没有"变了没有"的读数 —— 一个节点悄悄消失，与"本来就只有这么多"
//! 在屏幕上完全一样。同族于"跳过必须被计数"。
//!
//! 判据只用纯函数（不碰终端）：差分正确、且 **0/0 时不画标记**（不画空标记）。

use cellrix_ui::app::{diff_marker, node_diff};

#[test]
fn appearing_and_vanishing_nodes_are_counted_and_silent_when_nothing_changed() {
    let prev = vec!["a".to_string(), "b".to_string()];
    let curr = vec!["a".to_string(), "c".to_string(), "d".to_string()];

    assert_eq!(node_diff(&prev, &curr), (2, 1), "出现 2（c,d）/ 消失 1（b）");
    assert_eq!(node_diff(&prev, &prev), (0, 0), "没变 ⇒ 0/0");

    assert_eq!(diff_marker(0, 0), None, "没变 ⇒ 不出现标记（不画空标记）");
    assert_eq!(diff_marker(2, 1).as_deref(), Some("[nodes:+2 -1] "), "变了 ⇒ 报数");
    assert_eq!(
        diff_marker(0, 3).as_deref(),
        Some("[nodes:+0 -3] "),
        "只消失也要报（否则删除不可见）"
    );
}
