//! **状态栏不承载正文**（2026-12-10 · 附录 N.4 第 1 条）。
//!
//! 反样本：把被复制的正文回显进状态栏 ⇒ 这条必须红。
//! 依据：状态栏是**读数区**，正文进去会挤掉真正的读数（实测被挤成 `[layout:1 u`）。

use cellrix_ui::app::copy_marker;

#[test]
fn the_status_bar_reports_sizes_and_never_echoes_text() {
    let m = copy_marker(17, 13);
    assert_eq!(m, "[copy:17x13]", "只报尺寸");
    assert!(!m.contains('你') && !m.contains("Hello"), "不得回显任何正文");
}
