use ratatui::widgets::{Block, Borders, Widget, Gauge, Paragraph};
use ratatui::text::Text;
use ratatui::style::Style;
use cellrix_protocol::SemanticNode;
use crate::widgets::WidgetContext;

pub struct ProgressBarWidget<'a> {
    node: &'a SemanticNode,
    ctx: &'a WidgetContext<'a>,
}

impl<'a> ProgressBarWidget<'a> {
    pub fn new(node: &'a SemanticNode, ctx: &'a WidgetContext<'a>) -> Self {
        Self { node, ctx }
    }
}

impl<'a> Widget for ProgressBarWidget<'a> {
    fn render(self, area: ratatui::layout::Rect, buf: &mut ratatui::buffer::Buffer) {
        /* **缺字段必须看得出来**（phyt-DNA `ADR-20261025-failure-diagnosis-must-be-positive`：信号要正面说，不许用合法值反推）。
         * 以前 key 不在就画 0% —— 与「真的是 0%」不可区分，属于静默降级。
         * 现在画一条具名提示，既不崩也不冒充数据。 */
        let percent = match self.node.content().get("percent").and_then(|v| v.as_f64()) {
            Some(v) => v.clamp(0.0, 100.0) as u16,
            None => {
                let msg = format!("⚠ 缺字段 percent（node={}）", self.node.id());
                let para = Paragraph::new(Text::from(msg))
                    .block(Block::default().borders(Borders::ALL).title(self.node.label()))
                    .style(self.ctx.theme.style_secondary());
                para.render(area, buf);
                return;
            }
        };
        let gauge = Gauge::default()
            .block(Block::default().borders(Borders::ALL).title(self.node.label()))
            .gauge_style(Style::default().fg(self.ctx.theme.reasoning))
            .percent(percent);
        gauge.render(area, buf);
    }
}
#[cfg(test)]
mod missing_field_tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use cellrix_layout::LayoutOutput;
    use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};
    use std::collections::HashMap;

    fn empty_layout() -> LayoutOutput {
        LayoutOutput {
            node_rects: Vec::new(),
            slot_rects: Vec::new(),
            active_node_per_slot: HashMap::new(),
            slot_nodes: HashMap::new(),
            unbound_nodes: Vec::new(),
            hidden_nodes: Vec::new(),
        }
    }

    fn painted(node: &cellrix_protocol::SemanticNode) -> String {
        let snap = SemanticSnapshot::new(0, "ok".into());
        let layout = empty_layout();
        let theme = crate::Theme::default();
        let focus = crate::FocusManager::default();
        let ctx = WidgetContext {
            theme: &theme,
            snapshot: &snap,
            layout: &layout,
            is_zen: false,
            focus_manager: &focus,
            chat: None,
        };
        let backend = TestBackend::new(48, 5);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.size();
                ProgressBarWidget::new(node, &ctx).render(area, frame.buffer_mut());
            })
            .unwrap();
        // 缓冲区里宽字符的后继格是空格 ⇒ 判断前先去掉空格（否则「缺 字 段」匹配不上）
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
            .replace(' ', "")
    }

    /// 缺 `percent` 必须**看得出来**：屏上要出现具名提示，而不是一条合法的 0% 进度条。
    /// 反样本：字段在时**不得**出现提示（否则就是「总是报缺」的噪声）。
    #[test]
    fn a_missing_percent_says_so_instead_of_looking_like_zero() {
        let missing = IntentApplier::node(
            "p1",
            NodeType::ProgressBar,
            "Progress",
            serde_json::json!({}),
        );
        let text = painted(&missing);
        assert!(
            text.contains("缺字段percent"),
            "缺字段必须具名说出，实际画的是：{text:?}"
        );

        let ok = IntentApplier::node(
            "p2",
            NodeType::ProgressBar,
            "Progress",
            serde_json::json!({"percent": 42.0}),
        );
        let text_ok = painted(&ok);
        assert!(
            !text_ok.contains("缺字段"),
            "字段在时不得报缺（反样本）：{text_ok:?}"
        );
    }
}
