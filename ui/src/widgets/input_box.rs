// ui/src/widgets/input_box.rs
//! Input panel widget — the dynamic-attribute input box.
//!
//! When an action button declares `needs_input=true` (e.g. the agent's
//! `send_message`), the renderer instantiates this widget instead of the
//! plain action button. It renders the conversation record (who + timestamp
//! + text, isomorphic with the WebUI message flow), the input line, and the
//! last-send status — inside the node's own grid slot, so background,
//! borders and focus all follow the Cellrix theme and the semantic tree.
//! Nothing here is hardcoded: label/placeholder come from the node, colors
//! come from the theme, row count adapts to the slot height.

use ratatui::widgets::{Block, Borders, Paragraph, Widget};
use ratatui::text::Text;
use ratatui::style::{Style, Modifier};
use cellrix_protocol::SemanticNode;
use crate::widgets::{WidgetContext, ChatUiState};

pub struct InputBoxWidget<'a> {
    node: &'a SemanticNode,
    ctx: &'a WidgetContext<'a>,
    chat: &'a ChatUiState<'a>,
}

impl<'a> InputBoxWidget<'a> {
    /// 思考块的可见行：折叠 ⇒ 最新非空一行；展开 ⇒ 窗口化多行（`thinking_scroll`）。
    /// 返回 `(单个 Line 文本, 是否还有更多行)`。
    /// 已完成的轮：**只留一行**（最近一句），不看展开开关。
    fn think_view_folded(&self, text: &str, width: u16) -> Vec<String> {
        /* `min(宽度留给摘要的列数, 配置上限)`：宽度决定放得下多少，配置决定最多信多少。 */
        let cap = (width.saturating_sub(12) as usize)
            .min(self.chat.think_summary_chars as usize)
            .max(1);
        let line = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
        if line.is_empty() { return Vec::new(); }
        let shown: String = line.chars().take(cap).collect();
        let ell = if line.chars().count() > cap { "…" } else { "" };
        vec![format!("  │ Think {shown}{ell}")]
    }

    fn think_view(&self, text: &str, width: u16) -> Vec<String> {
        let cap = width.saturating_sub(12) as usize;
        if !self.chat.thinking_expanded {
            let line = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
            if line.is_empty() { return Vec::new(); }
            let shown: String = line.chars().take(cap).collect();
            let ell = if line.chars().count() > cap { "…" } else { "" };
            return vec![format!("  │ Think {shown}{ell}")];
        }
        let all: Vec<&str> = text.lines().collect();
        let total = all.len() as u16;
        let h = self.chat.thinking_max_rows.max(1);
        let (a, b) = crate::presentation::process_window(total, self.chat.thinking_scroll, h);
        /* **按宽度折行**（2026-12-11 实测：长句不折 ⇒ 续行跑到边框外/无缩进）。 */
        let indent = "  │ ";
        let body_w = (width as usize)
            .saturating_sub(indent.len() + 2)
            .max(crate::presentation::MIN_TEXT_WIDTH as usize);
        let mut out: Vec<String> = Vec::new();
        for l in all.iter().skip(a as usize).take((b - a) as usize) {
            for row in crate::widgets::wrap_with_indent(l, body_w, indent) {
                out.push(if row.starts_with(indent) { row } else { format!("{indent}{row}") });
            }
        }
        if total > h {
            out.push(format!("  │ … {total} 行（alt+↑/↓ 翻）"));
        }
        out
    }

    pub fn new(node: &'a SemanticNode, ctx: &'a WidgetContext<'a>, chat: &'a ChatUiState<'a>) -> Self {
        Self { node, ctx, chat }
    }

    fn placeholder(&self) -> String {
        self.node
            .content()
            .get("placeholder")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "message...".to_string())
    }
}

impl<'a> Widget for InputBoxWidget<'a> {
    fn render(self, area: ratatui::layout::Rect, buf: &mut ratatui::buffer::Buffer) {
        /* **先清区再画**（2026-12-11 实测）：本控件用 `Paragraph` 逐行画，行数变少时
         * **上一帧的旧行仍留在缓冲区** ⇒ 同一段话出现两遍、字符互相覆盖（真机截图可见）。
         * 这一步是"画之前把地擦干净"，不是额外状态。 */
        let blank = " ".repeat(area.width as usize);
        for y in area.y..area.y + area.height {
            buf.set_string(area.x, y, &blank, ratatui::style::Style::default());
        }
        let node_focused = self.ctx.focus_manager.is_focused(&self.node.id());
        let active = node_focused && self.chat.input_active;

        let border_style = if node_focused {
            self.ctx.theme.style_focus()
        } else {
            self.ctx.theme.style_secondary()
        };
        /* 标题**恒定**：基础名不变，输入态只加后缀（"同一位置只能有一个语义"）。 */
        let title = if active {
            format!(" [ {}{} ] ", self.node.label(), " · 输入中")
        } else {
            format!(" [ {} ] ", self.node.label())
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .border_style(border_style);

        // Content rows adapt to the slot height: status + input lines are
        // fixed, everything else belongs to the conversation record.
        /* 底部固定占 3 行：**分隔线 + 输入 + 状态**（<5 行的矮面板退回 2 行，不画线）。 */
        let inner_h = area.height.saturating_sub(2).max(2) as usize;
        let tail_rows = if inner_h >= 5 { 3 } else { 2 };
        let record_rows = inner_h.saturating_sub(tail_rows).max(1);

        let mut lines: Vec<ratatui::text::Line> = Vec::new();
        /* 滚动以「行」为单位（对齐 ChatUiState.scroll 的契约）：长消息折行后也读得到。
         * 先构造全部历史，再按 record_rows 取窗口；不再用「只取 N 条消息」假滚动。 */
        let force_bottom = matches!(self.chat.history.last().map(|e| e.who), Some(crate::app::state::ChatWho::Driver));
        let mut tail: Vec<_> = if self.chat.input_only { Vec::new() } else { self.chat.history.iter().rev().collect() };
        tail.dedup_by(|a, b| {
            a.who == crate::app::state::ChatWho::Helix && b.who == a.who && a.text() == b.text()
        });
        /* 相邻的两条**同文回复**只画一条（2026-12-06）。原因是结构性的：事件流与动作响应走两条通道，
         * 谁先到不确定 —— 回复先到则"流式草稿"变成第二条；流式先到则同一段正文被追加两遍。
         *
         * **2026-12-10 更正**：另有一层在 `handler.rs` 已经处理 —— 动作响应到达时，
         * 若最后一条是 Helix 就**覆盖其正文**（"谁在最后谁说了算"），否则才追加。
         * 所以这里不是"唯一的防线"，而是**顺序不利时**的第二道：事件流的副本晚到 ⇒ 两条并存 ⇒ 靠文本比对压掉。
         * **真正的修法仍是共同 id**（未做，具名）：只有身份能回答"这两条是不是同一句"，
         * 文本比对在两种情况下会误伤 —— 用户真的连发两次同样的话；以及两句话恰好内容相同。 */
        let last_helix_pos = tail.iter().position(|e| e.who == crate::app::state::ChatWho::Helix);
        /* ── 对账口（2026-12-11 · 附录 I.6）：装配侧几何 vs `msg_geometry` 参照物 ──
         * 记录区从这一行开始 ⇒ 起始行以它为基点。
         * 参照物**独立**实现（不调用 `wrap_with_indent`），否则两边同错也算"一致"。 */
        let record_base = lines.len() as u16;
        let mut assembled_geom: Vec<(usize, u16, u16)> = Vec::new();
        let mut oracle_spans: Vec<crate::widgets::msg_geometry::MsgSpan> = Vec::new();
        /* 正文在循环里被借用两处（画 + 参照物）⇒ 先取出一份，避免在循环内借来借去。 */
        let oracle_texts: Vec<String> = tail.iter().rev().map(|e| e.text()).collect();
        for (pos, entry) in tail.iter().rev().enumerate() {
            let start_row = lines.len() as u16 - record_base;
            let who = match entry.who {
                crate::app::state::ChatWho::Driver => "你",
                crate::app::state::ChatWho::Helix => "Helix",
                crate::app::state::ChatWho::System => "系统",
                crate::app::state::ChatWho::Unknown => "未知",
            };
            /* 参照物输入必须在**同一处**取前缀宽，否则两边量的不是同一个宽度。 */
            let prefix_for_oracle = if entry.is_error() {
                2
            } else {
                unicode_width::UnicodeWidthStr::width(format!("{who} {}  ", entry.ts).as_str()) as u16
            };
            oracle_spans.push(crate::widgets::msg_geometry::MsgSpan {
                idx: pos,
                text: oracle_texts[pos].as_str(),
                prefix_width: prefix_for_oracle,
                /* 工具块：每个 1 行 ⇒ **进模型**（不建模它，真链上几乎每条回答都会被跳过）。
                 * 思考块：折叠 1 行 / 展开成窗口，行数依赖轮次与折叠档 ⇒ **具名跳过**。 */
                tool_rows: entry
                    .blocks
                    .iter()
                    .filter(|b| matches!(b, crate::blocks::Block::Tool { .. }))
                    .count() as u16,
                has_unmodelled_reasoning: entry
                    .blocks
                    .iter()
                    .any(|b| matches!(b, crate::blocks::Block::Reasoning(_) | crate::blocks::Block::Proof(_))),
            });
            let who_style = match entry.who {
                crate::app::state::ChatWho::Driver => self.ctx.theme.style_reasoning(),
                crate::app::state::ChatWho::Helix => {
                    /* **错误行**用错误色（2026-12-11）：失败不该长得像回答。 */
                    let fg = if entry.is_error() {
                        ratatui::style::Color::Rgb(224, 108, 117)
                    } else {
                        self.ctx.theme.reasoning
                    };
                    Style::default().fg(fg).bg(self.ctx.theme.background)
                }
                crate::app::state::ChatWho::System | crate::app::state::ChatWho::Unknown => {
                    Style::default()
                        .fg(self.ctx.theme.reasoning)
                        .bg(self.ctx.theme.background)
                }
            };
            // 前缀与正文分开：续行用**与前缀等宽的缩进**挂上去（同一句的下一行不冒充下一条）
            /* **错误走次级槽**（2026-12-11 · F5）：失败不是"助手说了一句话"，
             * 所以不套 `Helix 时间戳` 抬头，只画 `✗ …`（错误色）。 */
            if entry.is_error() {
                let indent = "  ".to_string();
                let w = (area.width as usize)
                    .saturating_sub(4)
                    .max(crate::presentation::MIN_TEXT_WIDTH as usize);
                for row in crate::widgets::wrap_with_indent(&entry.text(), w, &indent) {
                    lines.push(ratatui::text::Line::from(ratatui::text::Span::styled(
                        format!("  {row}"),
                        Style::default()
                            .fg(ratatui::style::Color::Rgb(224, 108, 117))
                            .bg(self.ctx.theme.background),
                    )));
                }
                assembled_geom.push((pos, start_row, lines.len() as u16 - record_base - start_row));
                continue;
            }
            let prefix = format!("{who} {}  ", entry.ts);
            let indent = " ".repeat(unicode_width::UnicodeWidthStr::width(prefix.as_str()));
            let text_w = (area.width as usize)
                .saturating_sub(indent.len() + 2)
                .max(crate::presentation::MIN_TEXT_WIDTH as usize);
            /* **按块渲染**（2026-12-11 · DSH `assistant.ts` 语义）：块的**发生顺序**就是绘制顺序。
             * 思考块 → 一行 dim 摘要（展开时窗口化）；工具块 → 一行；正文块 → 正常换行。 */
            if std::env::var("CELLRIX_BLOCKS_TRACE").is_ok() {
                let kinds: Vec<String> = entry.blocks.iter().map(|b| match b {
                    crate::blocks::Block::Reasoning(t) => format!("think({}):{}", t.chars().count(), t.chars().take(24).collect::<String>()),
                    crate::blocks::Block::Text(t) => format!("text({}):{}", t.chars().count(), t.chars().take(24).collect::<String>()),
                    crate::blocks::Block::Tool { name, .. } => format!("tool({name})"),
                    crate::blocks::Block::Proof(t) => format!("proof({})", t.chars().count()),
                }).collect();
                eprintln!("[blocks] who={:?} n={} {kinds:?}", entry.who, self.chat.history.len());
            }
            let mut first = true;
            /* **整轮折叠**（2026-12-11）：不是最后一条助手消息 ⇒ 已完成的轮 ⇒ 过程只留 1 行。
             * 与策略表 `fold_completed_turns` 联动（verbose 档不折叠）。 */
            let completed_turn = self.chat.fold_completed_turns && Some(pos) != last_helix_pos.map(|i| tail.len() - 1 - i);
            let dim = Style::default().fg(self.ctx.theme.secondary).bg(self.ctx.theme.background);
            for block in entry.blocks.iter() {
                match block {
                    crate::blocks::Block::Reasoning(t) => {
                        let lines_before = lines.len();
                        for l in if completed_turn { self.think_view_folded(t, area.width) } else { self.think_view(t, area.width) } {
                            lines.push(ratatui::text::Line::from(ratatui::text::Span::styled(l, dim)));
                        }
                        let _ = lines_before;
                    }
                    crate::blocks::Block::Proof(t) => {
                        let summary = t.lines().find(|l| !l.trim().is_empty()).unwrap_or("L2 derivation").trim();
                        let cap = area.width.saturating_sub(20) as usize;
                        let shown: String = summary.chars().take(cap.max(1)).collect();
                        if !self.chat.thinking_expanded {
                            lines.push(ratatui::text::Line::from(ratatui::text::Span::styled(
                                format!("  │ Proof {shown}{}  [alt+t 展开]", if summary.chars().count() > cap.max(1) { "…" } else { "" }), dim)));
                        } else {
                            for l in t.lines() {
                                lines.push(ratatui::text::Line::from(ratatui::text::Span::styled(format!("  │ {l}"), dim)));
                            }
                        }
                    }
                    crate::blocks::Block::Tool { name, ok, ms } => {
                        let mark = if *ok { "✓" } else { "✗" };
                        /* 耗时**没有**就别说 0ms（`ToolCallEnd` 目前不带耗时）：假的 0 也是假读数。 */
                        let timing = if *ms > 0 { format!(" {ms}ms") } else { String::new() };
                        lines.push(ratatui::text::Line::from(ratatui::text::Span::styled(
                            format!("  │ tool {name} {mark}{timing}"), dim)));
                    }
                    crate::blocks::Block::Text(t) => {
                        for (i, row) in crate::widgets::wrap_with_indent(t, text_w, &indent).into_iter().enumerate() {
                            let mut spans = Vec::new();
                            if first && i == 0 {
                                spans.push(ratatui::text::Span::styled(format!("{who} "), who_style));
                                spans.push(ratatui::text::Span::styled(entry.ts.clone(), dim));
                                spans.push(ratatui::text::Span::raw("  "));
                                first = false;
                            }
                            spans.push(ratatui::text::Span::styled(row, Style::default()
                                .fg(self.ctx.theme.foreground).bg(self.ctx.theme.background)));
                            lines.push(ratatui::text::Line::from(spans));
                        }
                    }
                }
            }
            assembled_geom.push((pos, start_row, lines.len() as u16 - record_base - start_row));
            let _ = first;
        }
        let total_lines = lines.len();
        let max_scroll = total_lines.saturating_sub(record_rows);
        if !self.chat.input_only { if let Some(cell) = self.chat.scroll_max { cell.set(max_scroll); } }
        let scroll = if force_bottom { 0 } else { self.chat.scroll.min(max_scroll) };

        /* **对账一帧一次**（`CELLRIX_DEBUG_CHAT=1` 才打）：AGREE / SKIP / MISMATCH 三态都打，
         * 因为"没打这一行"不能被读成绿。标记全 ASCII（终端字节流里禁搜宽字符）。 */
        if std::env::var("CELLRIX_DEBUG_CHAT").is_ok() {
            let verdict = if oracle_spans.is_empty() {
                crate::widgets::msg_geometry::Verdict::Skip {
                    reason: "no_messages_in_this_draw",
                    idxs: Vec::new(),
                }
            } else {
                crate::widgets::msg_geometry::reconcile(
                    &assembled_geom,
                    &crate::widgets::msg_geometry::message_geometry(&oracle_spans, area.width),
                )
            };
            eprintln!("{}", verdict.as_log());
        }

        let input_text = if active {
            format!("> {}{}", self.chat.buffer, "▌")
        } else {
            /* **输入框内提示**（2026-12-11 · 前端修正 F1/C）：空时给一行用法，
             * 有内容时自然消失——不再需要独立的 `[Send message]` 按钮占一行。 */
            format!("> 输入消息…（{}）Enter 发送 · Shift+Enter 换行", self.placeholder())
        };
        lines.push(ratatui::text::Line::from(ratatui::text::Span::styled(
            input_text,
            Style::default()
                .fg(self.ctx.theme.foreground)
                .bg(self.ctx.theme.background),
        )));

        let status_text = match self.chat.last_response {
            Some(r) if r.starts_with("✗") => r.to_string(),
            Some(r) => r.to_string(),
            None => "（还没有对话，发第一句吧）".to_string(),
        };
        let status_style = match self.chat.last_response {
            Some(r) if r.starts_with("✗") => self.ctx.theme.style_alert(),
            _ => Style::default()
                .fg(self.ctx.theme.reasoning)
                .bg(self.ctx.theme.background),
        };
        lines.push(ratatui::text::Line::from(ratatui::text::Span::styled(
            status_text,
            status_style,
        )));

        /* 记录在上、**输入与状态钉在列底**（对话式版式：输入框永远在最下方）。
         * 行数不够时退化为"上到下"，不 panic。 */
        let inner = block.inner(area);
        block.render(area, buf);
        let (input_line, status_line) = (lines.pop(), lines.pop());
        if inner.height >= 3 {
            let record_area = ratatui::layout::Rect { height: inner.height - tail_rows as u16, ..inner };
            let tail_area = ratatui::layout::Rect {
                y: inner.y + inner.height - tail_rows as u16,
                height: tail_rows as u16,
                ..inner
            };
            let style = self.ctx.theme.style_default();
            if tail_rows == 3 {
                // 记录与输入之间的**分隔线**（对话式版式：两块视觉分离，不靠留白猜）
                let rule = "─".repeat(tail_area.width as usize);
                Paragraph::new(Text::from(vec![ratatui::text::Line::from(ratatui::text::Span::styled(
                    rule,
                    self.ctx.theme.style_secondary(),
                ))])).style(style).render(
                    ratatui::layout::Rect { height: 1, ..tail_area },
                    buf,
                );
            }
            /* 长消息**折行**（默认会按列硬截断 ⇒ 读不到后半句）。记录区自己折，不动数据。 */
            let visible_end = total_lines.saturating_sub(scroll);
            let visible_start = visible_end.saturating_sub(record_area.height as usize);
            let visible: Vec<_> = lines.get(visible_start..visible_end).unwrap_or(&[]).to_vec();
            Paragraph::new(Text::from(visible)).style(style).render(record_area, buf);
            if total_lines > record_area.height as usize {
                let track = record_area.height as usize;
                let thumb = ((track * track) / total_lines).max(1).min(track);
                let span = track.saturating_sub(thumb);
                let pos = if max_scroll == 0 { 0 } else { scroll * span / max_scroll };
                let x = area.x + area.width.saturating_sub(1);
                for i in 0..track {
                    let c = buf.get_mut(x, record_area.y + i as u16);
                    if i >= pos && i < pos + thumb { c.set_symbol("█"); c.set_fg(ratatui::style::Color::Rgb(130, 170, 230)); } else { c.set_symbol("│"); c.set_fg(ratatui::style::Color::Rgb(55, 75, 100)); }
                }
            }
            let pinned: Vec<_> = status_line.into_iter().rev().chain(input_line).collect();
            let pinned_area = if tail_rows == 3 {
                ratatui::layout::Rect { y: tail_area.y + 1, height: 2, ..tail_area }
            } else {
                tail_area
            };
            Paragraph::new(Text::from(pinned)).style(style).render(pinned_area, buf);
        } else {
            let mut all = lines;
            all.extend(input_line);
            all.extend(status_line);
            Paragraph::new(Text::from(all))
                .style(self.ctx.theme.style_default())
                .render(inner, buf);
        }
        if std::env::var("CELLRIX_DUMP_SCREEN").is_ok() {
            /* **画完就读回缓冲区**（2026-12-11）：真机"正文两份"到底是绘制问题还是还原器叠加，
             * 只有读回真实缓冲区能定案。 */
            let mut out = String::new();
            let w = buf.area.width as usize;
            for y in area.y..area.y + area.height {
                for x in area.x..area.x + area.width {
                    let i = (y as usize) * w + x as usize;
                    if let Some(c) = buf.content().get(i) { out.push_str(c.symbol()); }
                }
                out.push('\n');
            }
            eprintln!("[dump]\n{out}");
        }
    }
}
