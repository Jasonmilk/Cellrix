pub mod lights;
pub mod tag_strip;

use ratatui::widgets::Widget;
use cellrix_protocol::{SemanticNode, NodeType};
use crate::Theme;
use cellrix_layout::LayoutOutput;
use crate::FocusManager;

/// 取前 `n` 个**字符**（不加省略号）。用于 id / hash 这类短标签：
/// 屏幕上要的是"前几个字"，而 `&s[..n]` 是"前几个字节"——后者遇到中文会 panic。
/// **按显示宽度折行，续行挂缩进**（`indent` 与首行前缀等宽）。
///
/// 为什么自己折：`ratatui` 的 wrap 只能顶格续行，聊天记录里续行与"谁说的"错位，
/// 读者分不清那是同一句的下一行还是下一条。中文按**列**算（`unicode-width`），不按字符数。
pub(crate) fn wrap_with_indent(text: &str, width: usize, indent: &str) -> Vec<String> {
    use unicode_width::UnicodeWidthChar;
    let mut rows: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + w > width && !cur.is_empty() {
            rows.push(std::mem::take(&mut cur));
            used = 0;
        }
        cur.push(ch);
        used += w;
    }
    if !cur.is_empty() || rows.is_empty() {
        rows.push(cur);
    }
    rows.into_iter()
        .enumerate()
        .map(|(i, r)| if i == 0 { r } else { format!("{indent}{r}") })
        .collect()
}

pub(crate) fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// 按**字符**截断并加省略号（`&s[..n]` 会切在字节中间 ⇒ 遇到中文直接 panic）。
/// 这是今天修 `&hex[..]` 那一族的第三、第四例：`helix_mind_widget` 的 `&parameters[..40]`
/// 与 `prove_track` 的 `&h[..16]` 都属于「对 agent 数据按字节切」。
pub(crate) fn truncate_chars(s: &str, max_chars: usize) -> String {
    let total = s.chars().count();
    if total <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// **hex 颜色 → ratatui Color：唯一一处**（2026-12-04）。
///
/// 以前 `anaphase_widget.rs:33` 与 `helix_mind_widget.rs:33` 各抄一份，且都用
/// `&hex[0..2]` / `[2..4]` / `[4..6]` **按字节切片**：
///   · 字符串短于 6 字节 ⇒ panic（`byte index out of bounds`）
///   · 含多字节字符（例如中文）⇒ panic（切片落在字符中间）
/// 今天调用方都是 `&'static str` 常量，所以没炸；但这是**在绘制路径里的 panic 隐患**，
/// 而且两份实现意味着将来只修一处就会分叉。
///
/// 这里改成**不 panic** 的全函数：解析失败返回中性灰，并且按键名解析（支持 `#rgb` 缩写）。
pub(crate) fn hex_to_color(hex: &str) -> ratatui::style::Color {
    use ratatui::style::Color;
    let raw = hex.trim().trim_start_matches('#');
    let parse = |s: &str| u8::from_str_radix(s, 16).ok();
    let (r, g, b) = match raw.chars().count() {
        3 => {
            // #rgb 缩写：每个字符重复一次（#f0a ⇒ #ff00aa）
            let d: Vec<u8> = raw
                .chars()
                .map(|c| parse(&format!("{c}{c}")))
                .map(|v| v.unwrap_or(0))
                .collect();
            (d[0], d[1], d[2])
        }
        6 => {
            let bytes: Vec<char> = raw.chars().collect();
            let take = |i: usize| parse(&bytes[i..i + 2].iter().collect::<String>());
            match (take(0), take(2), take(4)) {
                (Some(r), Some(g), Some(b)) => (r, g, b),
                _ => return Color::Rgb(0x71, 0x71, 0x7A), // Slate Gray：解析失败的中性色
            }
        }
        _ => return Color::Rgb(0x71, 0x71, 0x7A),
    };
    Color::Rgb(r, g, b)
}

mod state_tree;
mod text_panel;
mod action_button;
mod input_box;
mod progress_bar;
mod code_diff;
mod metrics;
mod fallback;
mod audit;
pub mod prove_track;
mod pfp_widget;
mod security_notification;
mod helix_mind_widget;
mod anaphase_widget;
mod cockpit;
mod tentacle_widget;

pub use state_tree::StateTreeWidget;
pub use text_panel::TextPanelWidget;
pub use action_button::ActionButtonWidget;
pub use progress_bar::ProgressBarWidget;
pub use code_diff::CodeDiffWidget;
pub use metrics::MetricsWidget;
pub use fallback::FallbackWidget;
pub use audit::{AuditLogState, AuditLogWidget, AuditStatsWidget, AuditDetailWidget, AuditFilter};
pub use prove_track::{ProveTrackViewState, render_prove_track};
pub use pfp_widget::{PFPWidget, RiskLevelIndicator, PFPStatusBar};
pub use security_notification::{
    SecurityEvent, SecurityEventType, SecurityEventStatus, SecurityEventQueue,
    NotificationBanner, ConfirmDialog, ConfirmOption, EmergencyOverlay,
};
pub use helix_mind_widget::{
    CognitiveStatusWidget, MetabolismStatusWidget, KnowledgeGraphWidget, HelixSnapshotWidget,
};
pub use anaphase_widget::{
    CognitivePhaseIndicator, TaskDagWidget, HITLWidget, LifecycleWidget, AnaphaseSnapshotWidget,
};
pub use input_box::InputBoxWidget;
pub use cockpit::CockpitWidget;
pub use tentacle_widget::{
    ToolExecutionWidget, PluginAuditWidget, ToolCallChainWidget, TentacleSnapshotWidget,
};

/// Allow dead code here as these context fields are reserved for 
/// downstream widget rendering modules in the UI lifecycle.
/// Dynamic state of the input panel: the conversation record, the typed
/// buffer, the last-send status and whether input is active. The input box
/// widget renders exactly this — the UI derives it from AppState, the
/// widget never touches AppState directly.
pub struct ChatUiState<'a> {
    pub history: &'a [crate::app::state::ChatEntry],
    /// **未投影标记**（2026-12-13 封后门）：投影里没有这类事实时，屏上要**具名**，
    /// 不许画后门数据、也不许一片空白。每一项是一行纯 ASCII 标记（如 `[chat:unprojected]`）。
    pub unprojected: &'a [&'a str],
    pub buffer: &'a str,
    pub last_response: Option<&'a str>,
    pub input_active: bool,
    /// 记录向上翻了多少行（0 = 贴底）。**视图参数**，由 App 持有，不进 `AppState`。
    pub scroll: usize,
    /// 最近一次绘制测得的最大可滚动行数（App 用来把 scroll 夹在真实内容内；测试传 None）。
    pub scroll_max: Option<&'a std::cell::Cell<usize>>,
    /// **思考行摘要**（2026-12-10 · 参照 DSH 的折叠思考行）：
    /// 折叠态只显示**最新一行**（不是首行），dim 色、`Think` 前缀，让用户知道"这是推理，不是答案"。
    /// 空 ⇒ 不占行（没有思考就不画）。
    pub thinking: &'a str,
    /// 思考区是否展开（`alt+t`）；展开时**高度受限 + 内部滚动**（附录 M.3）。
    pub thinking_expanded: bool,
    /// 展开态距底部行数（0 = 贴底）。
    pub thinking_scroll: u16,
    /// 展开态最大行数（可配，留冗余）。
    pub thinking_max_rows: u16,
    /// **折叠态摘要的字符上限**（可配）：`CELLRIX_THINK_SUMMARY_CHARS` 的消费点。
    ///
    /// 为什么需要它：这个值过去只被 `layout_limits_from_env()` 解析、夹紧，**没有任何消费点**
    /// （折叠摘要的截断用的是 `宽度 − 12` 这个隐式值）⇒ 又一个"配置在、改了没效果"。
    /// 现在折叠摘要的 `cap = min(宽度 − 12, 本值)`：宽度决定"放得下多少"，本值决定"最多信多少"。
    pub think_summary_chars: u16,
    /// **只画输入行**（`chat` 槽）：历史已移到 `conversation` 槽（2026-12-10 · 对齐 DSH）。
    pub input_only: bool,
    /// **整轮折叠**（策略表 `fold_completed_turns`）：已完成的轮只留 1 行过程。
    pub fold_completed_turns: bool,
}

#[allow(dead_code)]
pub struct WidgetContext<'a> {
    pub theme: &'a Theme,
    pub snapshot: &'a cellrix_protocol::SemanticSnapshot,
    pub layout: &'a LayoutOutput,
    pub is_zen: bool,
    pub focus_manager: &'a FocusManager,
    /// Present when the tree declares a needs_input action button; the
    /// renderer passes it only when such a node is active.
    pub chat: Option<&'a ChatUiState<'a>>,
}

/// Allow dead code here as this factory function is a public API 
/// designed to be consumed by external widget instantiations.
#[allow(dead_code)]
pub fn create_widget<'a>(node: &'a SemanticNode, ctx: &'a WidgetContext) -> Box<dyn Widget + 'a> {
    match node.node_type() {
        NodeType::StateTree => Box::new(StateTreeWidget::new(node, ctx)),
        NodeType::TextPanel => Box::new(TextPanelWidget::new(node, ctx)),
        NodeType::ActionButton => {
            let needs_input = node
                .content()
                .get("needs_input")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if needs_input {
                if let Some(chat) = ctx.chat {
                    Box::new(InputBoxWidget::new(node, ctx, chat))
                } else {
                    Box::new(ActionButtonWidget::new(node, ctx))
                }
            } else {
                Box::new(ActionButtonWidget::new(node, ctx))
            }
        }
        NodeType::ProgressBar => Box::new(ProgressBarWidget::new(node, ctx)),
        NodeType::CodeDiff => Box::new(CodeDiffWidget::new(node, ctx)),
        NodeType::Metrics => Box::new(MetricsWidget::new(node, ctx)),
        NodeType::TagStrip => Box::new(tag_strip::TagStripWidget::new(node, ctx)),
        NodeType::Unknown => Box::new(FallbackWidget::new(node, ctx)),
    }
}

#[cfg(test)]
mod hex_color_tests {
    use super::hex_to_color;
    use ratatui::style::Color;

    /// 合法输入按彩色给；**任何**非法输入都不得 panic（绘制路径里 panic = 整个界面消失）。
    #[test]
    fn a_colour_string_never_panics_the_painter() {
        assert_eq!(hex_to_color("#5B5FC7"), Color::Rgb(0x5B, 0x5F, 0xC7));
        assert_eq!(hex_to_color("5B5FC7"), Color::Rgb(0x5B, 0x5F, 0xC7));
        assert_eq!(hex_to_color("#f0a"), Color::Rgb(0xFF, 0x00, 0xAA), "#rgb 缩写");

        // 旧实现（&hex[0..2] 按字节切）在这三种输入上都会 **panic**
        let fallback = Color::Rgb(0x71, 0x71, 0x7A);
        assert_eq!(hex_to_color("#fff"), Color::Rgb(0xFF, 0xFF, 0xFF), "#fff 是 #rgb 缩写（CSS 同义）");
        assert_eq!(hex_to_color("#ffff"), fallback, "长度为 4：既不是缩写也不是全写");
        assert_eq!(hex_to_color("红色"), fallback, "多字节字符（切片会落在字符中间）");
        assert_eq!(hex_to_color("zzzzzz"), fallback, "非十六进制");
        assert_eq!(hex_to_color(""), fallback, "空串");
    }
}

#[cfg(test)]
mod truncate_tests {
    use super::{truncate_chars, wrap_with_indent};

    /// 折行：**按列**（中文 2 列）、续行挂缩进。反样本：把宽度当字符数 ⇒ 中文行会超宽。
    #[test]
    fn wrapping_counts_columns_and_indents_continuations() {
        assert_eq!(wrap_with_indent("abcdef", 3, "  "), vec!["abc", "  def"]);
        // 汉字各占 2 列 ⇒ 宽 4 只能放 2 个
        assert_eq!(wrap_with_indent("中文测试", 4, ">> "), vec!["中文", ">> 测试"]);
        // 放得下就一行，别乱加缩进
        assert_eq!(wrap_with_indent("短", 10, "  "), vec!["短"]);
        // 空串给一行空（不吞掉条目）
        assert_eq!(wrap_with_indent("", 10, "  "), vec![""]);
    }


    /// 按**字符**截断：中文不 panic，且不切在字节中间（旧实现 `&s[..40]` 会 panic）。
    #[test]
    fn truncation_counts_characters_not_bytes() {
        assert_eq!(truncate_chars("short", 40), "short", "不到上限 ⇒ 原样");
        let cjk = "中文".repeat(30); // 60 个字符、180 字节
        let cut = truncate_chars(&cjk, 40);
        assert_eq!(cut.chars().count(), 41, "40 个字符 + 省略号");
        assert!(cut.ends_with('…'));
        // 恰好 40 字符：不截断、不加省略号
        let exact: String = "字".repeat(40);
        assert_eq!(truncate_chars(&exact, 40), exact);
        // 空串
        assert_eq!(truncate_chars("", 40), "");
    }
}
pub mod blocks;
pub mod msg_geometry;

/// **这个节点是不是"没有内容"**（纯函数）：空文本、空对象、空数组、空 branches 都算。
/// 判据两向：空 ⇒ 不画（省下矩形）；有内容 ⇒ 照画（不得误伤）。
pub fn is_empty_node(node: &cellrix_protocol::SemanticNode) -> bool {
    match node.content() {
        serde_json::Value::Null => true,
        serde_json::Value::String(s) => s.trim().is_empty(),
        serde_json::Value::Array(a) => a.is_empty(),
        serde_json::Value::Object(o) => {
            if o.is_empty() { return true; }
            // 只有 branches 且为空 ⇒ 空；只有 text 且为空 ⇒ 空
            let branches_empty = o.get("branches").and_then(|b| b.as_array()).map(|a| a.is_empty());
            let text_empty = o.get("text").and_then(|t| t.as_str()).map(|t| t.trim().is_empty());
            matches!((branches_empty, text_empty), (Some(true), _) | (_, Some(true)))
                && o.len() <= 1
        }
        _ => false,
    }
}
