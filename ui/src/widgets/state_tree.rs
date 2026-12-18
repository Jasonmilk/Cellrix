// ui/src/widgets/state_tree.rs
use ratatui::widgets::{Block, Borders, Paragraph, Widget};
use ratatui::text::Text;
use cellrix_protocol::SemanticNode;
use crate::widgets::WidgetContext;

pub struct StateTreeWidget<'a> {
    node: &'a SemanticNode,
    ctx: &'a WidgetContext<'a>,
    scroll: usize,
}

impl<'a> StateTreeWidget<'a> {
    pub fn new(node: &'a SemanticNode, ctx: &'a WidgetContext<'a>) -> Self {
        Self { node, ctx, scroll: 0 }
    }
    pub fn scroll(mut self, lines: usize) -> Self { self.scroll = lines; self }
}

impl<'a> Widget for StateTreeWidget<'a> {
    fn render(self, area: ratatui::layout::Rect, buf: &mut ratatui::buffer::Buffer) {
        // Query the focused state dynamically
        let is_focused = self.ctx.focus_manager.is_focused(&self.node.id());

        // 核心解耦点一：完全交由 Theme 统一审美驱动，告别硬编码！
        let border_style = if is_focused {
            self.ctx.theme.style_focus()
        } else {
            self.ctx.theme.style_secondary()
        };

        // Render localized indicators based on focus state
        let title = if is_focused {
            format!(" ● {} ", self.node.label())
        } else {
            format!(" 📁 {} ", self.node.label())
        };

        /* **画成树，不画 JSON**（2026-12-09 实读：屏上是 `{"branches": [` 这样的裸 JSON）。
         * 形状约定：`{"branches": ["a", "b"]}` ⇒ 每个元素一行、前面带树形前缀；
         * 其它形状仍按缩进 JSON 展示（没有约定就不硬编结构）。 */
        let content = render_tree(&self.node.content());
        
        let block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .border_style(border_style);
            
        let para = Paragraph::new(Text::from(content))
            .block(block)
            .style(self.ctx.theme.style_default())
            .scroll((self.scroll as u16, 0));
        para.render(area, buf);
    }
}

/// 把 `{"branches": [...]}` 画成树；其它形状退回缩进 JSON（**不猜结构**）。
pub fn render_tree(content: &serde_json::Value) -> String {
    let Some(items) = content.get("branches").and_then(|b| b.as_array()) else {
        return serde_json::to_string_pretty(content).unwrap_or_default();
    };
    let mut out = String::new();
    for (i, item) in items.iter().enumerate() {
        let last = i + 1 == items.len();
        let line = match item {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        out.push_str(if last { "└─ " } else { "├─ " });
        out.push_str(&line);
        out.push('\n');
    }
    out.pop();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两向：**有 branches ⇒ 树形行、无 JSON 字面**；**无 branches ⇒ 退回缩进 JSON（不硬编）**。
    #[test]
    fn branches_are_drawn_as_a_tree_and_other_shapes_are_left_alone() {
        let tree = render_tree(&serde_json::json!({ "branches": ["anaphase", "turn 0"] }));
        assert!(tree.contains("├─ anaphase") && tree.contains("└─ turn 0"), "必须是树形：{tree}");
        assert!(!tree.contains("\"branches\""), "不得出现裸 JSON 键名：{tree}");

        let other = render_tree(&serde_json::json!({ "mode": "partner" }));
        assert!(other.contains("\"mode\""), "没有约定结构时退回 JSON，不猜");
    }
}
