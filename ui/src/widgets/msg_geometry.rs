//! **每消息几何**（2026-12-10 建 · 2026-12-11 补宽度模型与对账口）。
//!
//! 对话面板的"消息→行"装配同时承载：翻页/滚动、相邻同文去重、换行与等宽缩进。
//! 增量重画需要**每消息的起始行**，但它必须与这三件事用**同一套坐标**。
//!
//! 本模块给的是**判据的参照物**（oracle），**独立**于装配侧实现：
//! 它不调用 `wrap_with_indent`，而是自己按字符宽度算行数——否则两边同错也是"一致"。
//!
//! ## 2026-12-11 的两处修正（附录 I.6）
//!
//! 1. **宽度模型**：装配侧的可写宽度是 `width - (前缀宽 + 2)`（`text_w`），
//!    而参照物过去用**整条宽度** ⇒ 长消息上参照物少算（历史读数：装配 8 行 · 参照物 6 行）。
//!    现在每条的可用宽度由 `avail_width(width, prefix_width)` 给，前缀宽由调用方按
//!    `"{who} {ts}  "` 算（错误行是 `"  "` ⇒ 前缀宽 2）。
//! 2. **对账口**：参照物过去**没有调用方**（只有它自己的单元测试）⇒ 它烂掉也没人知道
//!    （"仪器不在树上"与"仪器死掉"长得一样）。现在 `input_box` 每次画记录都把装配侧几何交给
//!    `reconcile()`，并按 `verdict` 打一行 **ASCII** 诊断（`CELLRIX_DEBUG_CHAT=1` 时）。
//!
//! ## 具名不建模（跳过要说出来，不静默算）
//!
//! 思考块（折叠 1 行 / 展开成窗口）与工具块（每次 1 行）由装配侧另行拼行。
//! 参照物**不建模**它们 ⇒ 只要该条含这两类块，就对账降级为 `Skip(原因)`，
//! **不**把"没建模"当成"对上了"。

/// 该条消息的参照物输入（前缀宽度与"未建模块"都由调用方给，参照物不猜）。
#[derive(Debug, Clone, Copy)]
pub struct MsgSpan<'a> {
    /// 去重后序列里的稳定序号（只追加、不重排，见附录 I.1）。
    pub idx: usize,
    pub text: &'a str,
    /// 该条前缀的显示宽度：`"Helix 12:00  "` / `"你 12:00  "` 各不同；错误行是 `"  "` = 2。
    pub prefix_width: u16,
    /// 该条的**工具块行数**（每个工具块恰好 1 行：`  │ tool <name> ✓`，超宽时被裁剪不折行）。
    pub tool_rows: u16,
    /// 该条是否含**参照物未建模**的块（目前只有思考块：折叠 1 行 / 展开成窗口，行数依赖轮次与折叠档）。
    pub has_unmodelled_reasoning: bool,
}

/// 装配侧每条消息的可用宽度（**与 `input_box` 的 `text_w` 同构**）。
///
/// 与装配侧的对应关系必须逐字一致，否则"对账"只是在比两个不同的量：
/// 装配 `let text_w = width - (indent.len() + 2)`，下限是 `presentation::MIN_TEXT_WIDTH`（唯一字面量）。
pub fn avail_width(width: u16, prefix_width: u16) -> usize {
    (width as usize)
        .saturating_sub(prefix_width as usize + 2)
        .max(crate::presentation::MIN_TEXT_WIDTH as usize)
}

/// 该条消息在给定可用宽度下占的行数（**最少 1 行**：空消息也占一行）。
///
/// 模型 = **逐字符贪心装箱**，与装配侧的 `wrap_with_indent` 同一语义：
/// 宽度按 `unicode_width` 计；**不在 `\n` 处断行**（装配侧也不断，`\n` 宽 0）；
/// 本函数与装配原语的**逐数相等**由单元测试 `the_model_agrees_with_the_assembly_primitive` 守着。
pub fn rows_of(text: &str, avail: usize) -> u16 {
    use unicode_width::UnicodeWidthChar;
    let avail = avail.max(1);
    let mut rows = 1u16;
    let mut used = 0usize;
    for ch in text.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + w > avail && used > 0 {
            rows += 1;
            used = 0;
        }
        used += w;
    }
    rows
}

/// 去重后的可见序列 ⇒ `(idx, start_row, rows)`；另返回**被跳过**的 idx 列表。
///
/// 语义（附录 I.1）：`msgs` 是**去重之后**的序列，`usize` 是去重后的稳定序号。
pub fn message_geometry(msgs: &[MsgSpan<'_>], width: u16) -> (Vec<(usize, u16, u16)>, Vec<usize>) {
    let mut out = Vec::with_capacity(msgs.len());
    let mut skipped = Vec::new();
    let mut row = 0u16;
    for m in msgs {
        if m.has_unmodelled_reasoning {
            skipped.push(m.idx);
            continue;
        }
        let rows = rows_of(m.text, avail_width(width, m.prefix_width))
            .saturating_add(m.tool_rows);
        out.push((m.idx, row, rows));
        row = row.saturating_add(rows);
    }
    (out, skipped)
}

/// 对账结论（**三态**：不能只有"绿"和"红"——跳过必须具名，否则"没测到"会读成绿）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Agree { rows: u16 },
    /// 有条目未被参照物建模 ⇒ 本轮**未对账**（不是对上）。
    Skip { reason: &'static str, idxs: Vec<usize> },
    Mismatch { assembled: u16, oracle: u16, at: Option<usize> },
}

impl Verdict {
    /// 一行 **ASCII** 诊断（终端字节流里禁搜宽字符 ⇒ 机器标记必须全 ASCII）。
    pub fn as_log(&self) -> String {
        match self {
            Verdict::Agree { rows } => format!("[chat-geom] verdict=AGREE rows={rows}"),
            Verdict::Skip { reason, idxs } => {
                format!("[chat-geom] verdict=SKIP reason={reason} idxs={idxs:?}")
            }
            Verdict::Mismatch { assembled, oracle, at } => format!(
                "[chat-geom] verdict=MISMATCH assembled={assembled} oracle={oracle} first={}",
                at.map(|i| i.to_string()).unwrap_or_else(|| "none".to_string())
            ),
        }
    }
}

/// **装配侧几何 vs 参照物几何**：逐项比（分界 + 每项 rows），不只比总数（附录 I.2）。
pub fn reconcile(
    assembled: &[(usize, u16, u16)],
    (oracle, skipped): &(Vec<(usize, u16, u16)>, Vec<usize>),
) -> Verdict {
    if !skipped.is_empty() {
        return Verdict::Skip {
            reason: "unmodelled_blocks",
            idxs: skipped.clone(),
        };
    }
    let assembled_rows: u16 = assembled.iter().map(|(_, s, r)| s.saturating_add(*r)).max().unwrap_or(0);
    let oracle_rows: u16 = oracle.iter().map(|(_, s, r)| s.saturating_add(*r)).max().unwrap_or(0);
    let at = if assembled.len() != oracle.len() {
        Some(assembled.len().min(oracle.len()))
    } else {
        assembled
            .iter()
            .zip(oracle.iter())
            .find(|(a, b)| a != b)
            .map(|(a, _)| a.0)
    };
    match at {
        None if assembled_rows == oracle_rows => Verdict::Agree { rows: oracle_rows },
        _ => Verdict::Mismatch { assembled: assembled_rows, oracle: oracle_rows, at },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(idx: usize, text: &str, prefix_width: u16) -> MsgSpan<'_> {
        MsgSpan { idx, text, prefix_width, tool_rows: 0, has_unmodelled_reasoning: false }
    }

    /// **判据一：分界**——每条的 `start_row` 必须等于前一条 `start_row + rows`（逐项一致）。
    /// **判据二：总数**——末条 `start + rows` == 逐条累加。
    /// 反样本：把中间某条 `start_row` 故意 +1 ⇒ 分界红（总数仍对 ⇒ 只有第二条判据能抓）。
    #[test]
    fn geometry_totals_and_boundaries_are_both_checked() {
        let (g, skipped) = message_geometry(
            &[span(0, "short", 13), span(1, "a longer line that wraps", 13), span(2, "", 13)],
            20,
        );
        assert!(skipped.is_empty(), "纯正文条目不该被跳过");
        let mut expect = 0u16;
        for (idx, start, rows) in &g {
            assert_eq!(*start, expect, "第 {idx} 条的起始行必须紧接前一条");
            expect += rows;
        }
        let total = g.last().map(|(_, s, r)| s + r).unwrap_or(0);
        assert_eq!(total, expect, "总行数必须与逐条累加一致");
        assert_eq!(g[2].2, 1, "空消息必须占一行（否则「分界对了」只是巧合）");

        // 分界反样本：篡改中间一条的起始行 ⇒ 逐项比较必须抓到，而总数检查抓不到
        let mut bad = g.clone();
        bad[1].1 += 1;
        let verdict = reconcile(&bad, &(g.clone(), Vec::new()));
        assert!(matches!(verdict, Verdict::Mismatch { .. }), "分界错必须被判红：{verdict:?}");
    }

    /// **宽度模型**：同一条文本，前缀宽 +1 ⇒ 可用宽 -1 ⇒ 行数可以增加（此处正是边界）。
    /// 反样本（2026-12-11 的历史 bug）：用**整条宽度**算 ⇒ 长文本少算行 ⇒ 与装配侧对不上。
    #[test]
    fn the_prefix_width_is_part_of_the_model() {
        let text = "L".repeat(85);
        // 100 - 13 - 2 = 85 可用 ⇒ 85 字刚好 1 行
        let (fits, _) = message_geometry(&[span(0, &text, 13)], 100);
        assert_eq!(fits[0].2, 1, "85 可用宽 ⇒ 85 字 1 行");
        // 前缀宽 +1 ⇒ 84 可用 ⇒ 换行 1 次 ⇒ 2 行（宽度没进模型的话这里仍是 1 行）
        let (overflow, _) = message_geometry(&[span(0, &text, 14)], 100);
        assert_eq!(overflow[0].2, 2, "前缀宽 +1 ⇒ 85 字必须换成 2 行");
    }

    /// **模型保真**：参照物的行数必须与装配侧真正用的折行原语 `wrap_with_indent` 逐数相等。
    /// 这是参照物的**元判据**——参照物若与装配侧不同构，"对账"只是在比两个不同的量。
    #[test]
    fn the_model_agrees_with_the_assembly_primitive() {
        let long = "L".repeat(85);
        let corpus: [&str; 6] = [
            "",
            "short",
            &long,
            "中英混排 with ASCII 混排 and 更长一点的一行文字",
            "带换行\n的一行（装配侧不在 \\n 处断行 ⇒ 参照物也不得断）",
            "🙂🙂🙂 emoji 宽字符",
        ];
        for text in corpus {
            for avail in [8usize, 9, 12, 20, 41, 80] {
                let oracle = rows_of(text, avail);
                let assembly = crate::widgets::wrap_with_indent(text, avail, "  ").len() as u16;
                assert_eq!(
                    oracle, assembly,
                    "参照物与装配原语不同构：text={text:?} avail={avail} oracle={oracle} assembly={assembly}"
                );
            }
        }
    }

    /// **窄到夹紧时也必须逐数相等**（2026-12-11）：
    /// 两侧的最小可读宽度现在是同一个常量（`presentation::MIN_TEXT_WIDTH`）；过去是四处各写一个 `8`，
    /// 只要有人只改一处，两侧就会在"窄到夹紧"的宽度上分叉——而宽屏读数全绿（夹紧不生效）。
    /// **反样本**：把**某一侧**的夹紧值改掉（两侧不再同源）⇒ 本用例红（宽屏用例抓不到）。
    /// **不钉**常量的取值：改常量会让两侧同步变、形态不变 ⇒ 本条仍绿。那个数是可调参数，
    /// 钉它会变成"调参即红"的噪音；这里只钉"两侧同源"。
    #[test]
    fn the_reference_agrees_with_the_assembly_below_the_minimum_width() {
        let text = "一二三四五六七八九十".repeat(3);
        for width in [9u16, 10, 12, 14, 16, 20] {
            let avail = avail_width(width, 13);
            assert_eq!(
                avail,
                crate::presentation::MIN_TEXT_WIDTH as usize,
                "宽度 {width} 上必须夹到最小值（否则本用例没走到夹紧这条路径）"
            );
            let oracle = rows_of(&text, avail);
            let assembly = crate::widgets::wrap_with_indent(&text, avail, "  ").len() as u16;
            assert_eq!(oracle, assembly, "宽度 {width}：夹紧后两侧必须仍逐数相等");
        }
    }

    /// **历史读数**：装配 8 行 · 参照物 6 行 ⇒ 必须判 MISMATCH（这条证明判据抓得住当初那个缺口）。
    #[test]
    fn the_reading_that_started_this_is_a_mismatch() {
        let oracle = vec![(0usize, 0u16, 6u16)];
        let assembled = vec![(0usize, 0u16, 8u16)];
        let v = reconcile(&assembled, &(oracle, Vec::new()));
        match v {
            Verdict::Mismatch { assembled, oracle, .. } => {
                assert_eq!((assembled, oracle), (8, 6), "两个数都必须如实报出");
            }
            other => panic!("8 vs 6 必须判红，实得 {other:?}"),
        }
    }

    /// **工具块进模型**：每个工具块 1 行，与正文行数相加（不建模它 ⇒ 真链上几乎每条都被跳过）。
    #[test]
    fn tool_blocks_are_one_row_each() {
        let mut with_tools = span(0, "答", 13);
        with_tools.tool_rows = 2;
        let (g, skipped) = message_geometry(&[with_tools], 100);
        assert!(skipped.is_empty(), "工具块必须被建模，不该被跳过");
        assert_eq!(g[0].2, 3, "正文 1 行 + 两个工具块 2 行 = 3 行");
    }

    /// **跳过要具名**：有条目含未建模块 ⇒ 不得报 AGREE（"没测到"≠"绿"）。
    #[test]
    fn an_unmodelled_block_is_a_named_skip_not_an_agree() {
        let mut s = span(0, "abc", 13);
        s.has_unmodelled_reasoning = true;
        let geom = message_geometry(&[s], 100);
        assert_eq!(geom.1, vec![0], "含未建模块的条目必须被具名列出");
        let v = reconcile(&[(0, 0, 1)], &geom);
        assert!(matches!(v, Verdict::Skip { .. }), "不得报 AGREE：{v:?}");
        assert!(v.as_log().contains("SKIP"), "日志里必须出现 SKIP：{}", v.as_log());
    }
}
