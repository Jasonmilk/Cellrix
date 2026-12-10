//! **每消息几何**（2026-12-10 · Cellrix PLAN 附录 I 的落地第一步）。
//!
//! 对话面板的"消息→行"装配同时承载：翻页/滚动、相邻同文去重、换行与等宽缩进。
//! 增量重画需要**每消息的起始行**，但它必须与这三件事用**同一套坐标**。
//!
//! 本模块先给出**判据的参照物**（oracle）：给定去重后的可见序列与宽度，
//! 返回 `(msg_index, start_row, rows)`。装配侧改造后必须与它**逐项一致**。

/// 等宽前缀（`你 12:00  ` / `Helix 12:00  `）在续行上占的宽度。
pub fn indent_width(who_indent: u16) -> u16 { who_indent }

/// 给定消息文本与可用宽度，返回该消息占的行数（**最少 1 行**：空消息也占一行）。
pub fn rows_of(text: &str, width: u16) -> u16 {
    let w = width.max(1) as usize;
    let mut rows = 0usize;
    for line in text.split('\n') {
        let chars = unicode_width::UnicodeWidthStr::width(line).max(1);
        rows += chars.div_ceil(w);
    }
    rows.max(1) as u16
}

/// 去重后的可见序列 ⇒ `(msg_index, start_row, rows)`。
/// **语义（附录 I.1）**：`msgs` 是**去重之后**的序列，`usize` 是去重后的稳定序号。
pub fn message_geometry(msgs: &[(usize, &str)], width: u16) -> Vec<(usize, u16, u16)> {
    let mut out = Vec::with_capacity(msgs.len());
    let mut row = 0u16;
    for (idx, text) in msgs {
        let rows = rows_of(text, width);
        out.push((*idx, row, rows));
        row = row.saturating_add(rows);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **判据一：总数**——各消息 rows 之和 == 装配后总行数（末尾的 start+rows）。
    /// **判据二：分界**——每条的 `start_row` 必须等于前一条 `start_row + rows`（逐项一致）。
    /// 反样本：把 `start_row` 故意 +1 ⇒ 分界红（总数仍对 ⇒ 只有第二条判据能抓）。
    #[test]
    fn geometry_totals_and_boundaries_are_both_checked() {
        let g = message_geometry(&[(0, "short"), (1, "a longer line that wraps"), (2, "")], 10);
        assert_eq!(g.len(), 3);

        // 分界：逐项一致
        let mut expect = 0u16;
        for (idx, start, rows) in &g {
            assert_eq!(*start, expect, "第 {idx} 条的起始行必须紧接前一条");
            expect += rows;
        }
        // 总数：最后一条的 start+rows 即总行数
        let total = g.last().map(|(_, s, r)| s + r).unwrap_or(0);
        assert_eq!(total, expect, "总行数必须与逐条累加一致");

        // 空消息也占一行（否则"分界对了"只是巧合）
        assert_eq!(g[2].2, 1, "空消息必须占一行");
    }
}
