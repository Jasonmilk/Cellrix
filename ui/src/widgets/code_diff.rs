use ratatui::widgets::{Block, Borders, Paragraph, Widget};
use ratatui::text::Text;
use cellrix_protocol::SemanticNode;
use crate::widgets::WidgetContext;

pub struct CodeDiffWidget<'a> {
    node: &'a SemanticNode,
    ctx: &'a WidgetContext<'a>,
}

impl<'a> CodeDiffWidget<'a> {
    pub fn new(node: &'a SemanticNode, ctx: &'a WidgetContext<'a>) -> Self {
        Self { node, ctx }
    }
}

impl<'a> Widget for CodeDiffWidget<'a> {
    fn render(self, area: ratatui::layout::Rect, buf: &mut ratatui::buffer::Buffer) {
        /* 缺字段同理（phyt-DNA `ADR-20261025-failure-diagnosis-must-be-positive`）：说清**哪个 key 缺、哪个节点**，不要一句
         * 看起来像正常内容的 "No diff available"。 */
        let diff_text = match self.node.content().get("diff").and_then(|v| v.as_str()) {
            Some(t) => t.to_string(),
            None => format!("⚠ 缺字段 diff（node={}）", self.node.id()),
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .title(self.node.label())
            .border_style(self.ctx.theme.style_secondary());
        let para = Paragraph::new(Text::from(diff_text))
            .block(block)
            .style(self.ctx.theme.style_default());
        para.render(area, buf);
    }
}
