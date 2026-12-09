//! **标签条**（2026-12-06）：把一条一条的事实画成可分辨的标签，而不是一行散文。
//!
//! 内容契约（**数据先于表达**）：
//! ```json
//! {"tags":[{"label":"tool:calc","state":"ok","meta":"12ms","source":"tentacle"}]}
//! ```
//! `state ∈ {ok, fail, running, unknown}`；`source ∈ {tentacle, builtin, ""}`。
//! WebUI 将来画 chips 用的就是这份数据（同一条事实，两种表达）。
//!
//! 显示形态：`[ tool:calc ✓ 12ms ]`；状态不同**形状+颜色**都不同（不只靠颜色，色觉差异也能读）。

use crate::widgets::{Widget, WidgetContext};
use cellrix_protocol::SemanticNode;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// 一条标签（从节点内容解析出来的**纯数据**）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub label: String,
    pub state: String,
    pub meta: String,
    pub source: String,
}

impl Tag {
    /// 屏上一格标签的文本：`[ label ✓ meta ]`。
    pub fn text(&self) -> String {
        let mark = match self.state.as_str() {
            "ok" => "✓",
            "fail" => "✗",
            "running" => "…",
            _ => "?",
        };
        let src = if self.source.is_empty() { String::new() } else { format!(" ·{}", self.source) };
        if self.meta.is_empty() {
            format!("[ {} {mark}{src} ]", self.label)
        } else {
            format!("[ {} {mark} {}{src} ]", self.label, self.meta)
        }
    }

    pub fn color(&self) -> Color {
        match self.state.as_str() {
            "ok" => Color::Rgb(152, 195, 121),
            "fail" => Color::Rgb(224, 108, 117),
            "running" => Color::Rgb(229, 192, 123),
            _ => Color::Rgb(113, 113, 122),
        }
    }
}

/// 从节点内容解析标签（**唯一解析点**；坏一条就跳过一条，不整条崩）。
pub fn tags_from_content(node: &SemanticNode) -> Vec<Tag> {
    let mut out = Vec::new();
    let Some(arr) = node.content().get("tags").and_then(|t| t.as_array()) else {
        return out;
    };
    for t in arr {
        let label = t.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if label.is_empty() {
            continue;
        }
        out.push(Tag {
            label,
            state: t.get("state").and_then(|v| v.as_str()).unwrap_or("unknown").to_string(),
            meta: t.get("meta").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            source: t.get("source").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        });
    }
    out
}

pub struct TagStripWidget<'a> {
    node: &'a SemanticNode,
    ctx: &'a WidgetContext<'a>,
}

impl<'a> TagStripWidget<'a> {
    pub fn new(node: &'a SemanticNode, ctx: &'a WidgetContext<'a>) -> Self {
        Self { node, ctx }
    }
}

impl Widget for TagStripWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let block = ratatui::widgets::Block::default()
            .borders(ratatui::widgets::Borders::ALL)
            .title(format!(" {} ", self.node.label()))
            .border_style(self.ctx.theme.style_secondary());
        let inner = block.inner(area);
        block.render(area, buf);

        let tags = tags_from_content(self.node);
        if tags.is_empty() {
            Paragraph::new(Line::from(Span::styled(
                "（没有标签）",
                self.ctx.theme.style_secondary(),
            )))
            .render(inner, buf);
            return;
        }
        // 一行放不下就换行：标签之间留一个空格
        let mut lines: Vec<Line> = Vec::new();
        let mut cur: Vec<Span> = Vec::new();
        let mut used = 0usize;
        for t in tags {
            let text = format!("{} ", t.text());
            let w = text.chars().count();
            if used + w > inner.width as usize && !cur.is_empty() {
                lines.push(Line::from(std::mem::take(&mut cur)));
                used = 0;
            }
            used += w;
            cur.push(Span::styled(
                text,
                Style::default().fg(t.color()).add_modifier(Modifier::BOLD),
            ));
        }
        if !cur.is_empty() {
            lines.push(Line::from(cur));
        }
        Paragraph::new(lines).render(inner, buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cellrix_protocol::{IntentApplier, NodeType};

    fn node(content: serde_json::Value) -> SemanticNode {
        IntentApplier::node("t", NodeType::TagStrip, "Tools", content)
    }

    /// 三种状态**形状不同**（不只靠颜色），来源前缀可见；坏条目跳过不崩。
    #[test]
    fn tags_carry_state_shape_and_source() {
        let n = node(serde_json::json!({"tags":[
            {"label":"tool:calc","state":"ok","meta":"12ms","source":"tentacle"},
            {"label":"tool:weather","state":"fail","meta":"40ms","source":"tentacle"},
            {"label":"tool:memory_when","state":"running","source":"builtin"},
            {"label":""}
        ]}));
        let tags = tags_from_content(&n);
        assert_eq!(tags.len(), 3, "空 label 跳过");
        assert_eq!(tags[0].text(), "[ tool:calc ✓ 12ms ·tentacle ]");
        assert!(tags[1].text().contains('✗'), "失败必须是另一种形状");
        assert!(tags[2].text().contains('…'), "运行中必须是第三种形状");
        assert_ne!(tags[0].color(), tags[1].color(), "成功/失败颜色必须不同");
    }
}
