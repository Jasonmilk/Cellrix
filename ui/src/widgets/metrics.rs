use ratatui::widgets::{Block, Borders, Paragraph, Widget};
use ratatui::text::Text;
use cellrix_protocol::SemanticNode;
use crate::widgets::WidgetContext;

pub struct MetricsWidget<'a> {
    node: &'a SemanticNode,
    ctx: &'a WidgetContext<'a>,
}

impl<'a> MetricsWidget<'a> {
    pub fn new(node: &'a SemanticNode, ctx: &'a WidgetContext<'a>) -> Self {
        Self { node, ctx }
    }
}

/// 把指标内容压成一行（纯函数，便于判据）。
pub fn compact(v: &serde_json::Value) -> String {
    if let Some(st) = v.get("status").and_then(|x| x.as_str()) {
        let mark = if st.eq_ignore_ascii_case("available") || st.eq_ignore_ascii_case("up") { "✓" } else { "✗" };
        let tier = v.get("tier").and_then(|x| x.as_str()).map(|t| format!(" · {t}")).unwrap_or_default();
        return format!("{mark} {st}{tier}");
    }
    if let Some(obj) = v.as_object() {
        if !obj.is_empty() {
            return obj
                .iter()
                .map(|(k, val)| format!("{k}={}", val.as_str().map(str::to_string).unwrap_or_else(|| val.to_string())))
                .collect::<Vec<_>>()
                .join(", ");
        }
    }
    serde_json::to_string(v).unwrap_or_default()
}

impl<'a> Widget for MetricsWidget<'a> {
    fn render(self, area: ratatui::layout::Rect, buf: &mut ratatui::buffer::Buffer) {
        /* **一行摘要，不糊 JSON**（2026-12-11 实测：生态节点在屏上是 `{"status":"Available"…}`）。
         * 规则：有 `status` ⇒ `✓/✗ status`（+ tier）；否则 `k=v` 用 `, ` 连接；再不行退回 JSON。 */
        let content = compact(&self.node.content());
        let block = Block::default()
            .borders(Borders::ALL)
            .title(self.node.label())
            .border_style(self.ctx.theme.style_secondary());
        let para = Paragraph::new(Text::from(content))
            .block(block)
            .style(self.ctx.theme.style_default());
        para.render(area, buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 判据两向：有 status ⇒ 行内摘要（不含 JSON 花括号）；空对象 ⇒ 退回 JSON（不编内容）。
    #[test]
    fn metrics_render_as_a_line_not_as_json() {
        let a = compact(&serde_json::json!({"status": "Available", "tier": "Native"}));
        assert_eq!(a, "✓ Available · Native");
        assert!(!a.contains('{'), "不得出现 JSON 花括号：{a}");

        let b = compact(&serde_json::json!({"status": "Unavailable"}));
        assert!(b.starts_with('✗'), "不可用必须显式：{b}");

        let c = compact(&serde_json::json!({}));
        assert_eq!(c, "{}", "没有可摘要的字段 ⇒ 如实给 JSON（不编）");
    }
}
