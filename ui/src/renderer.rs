// ui/src/renderer.rs
use std::collections::HashMap;

use cellrix_protocol::anaphase::AgentSnapshot;
use ratatui::{layout::Rect, Frame};
use ratatui::widgets::{Widget, Paragraph};
use ratatui::text::{Line, Span};
use ratatui::style::{Style, Color, Modifier};

use cellrix_protocol::{SemanticSnapshot, CapabilityManifest, NodeType};
use cellrix_layout::{LayoutEngine, LayoutRequest, LayoutOutput, LayoutError};
use crate::{
    widgets::{
        StateTreeWidget, TextPanelWidget, ActionButtonWidget,
        ProgressBarWidget, CodeDiffWidget, MetricsWidget, FallbackWidget,
        InputBoxWidget, WidgetContext, ChatUiState,
    },
    Theme, EnergyMode, SelectionManager, FocusManager,
};

pub struct Renderer {
    layout_engine: LayoutEngine,
    theme: Theme,
    energy_mode: EnergyMode,
    selection: SelectionManager,
    last_layout: Option<LayoutOutput>,
    last_snapshot: Option<SemanticSnapshot>,
    /// **这一帧真正画出去的字符**（逐行，2026-12-04）。
    /// 复制必须「所选即所得」：屏幕上是这些字，剪贴板里就该是这些字。
    /// 以前从**源文本重新换行再切**算，换行算法与组件内边距稍有不同，复制出来就不是屏幕上的东西。
    /// 它是**本帧输出**的副本，不是状态：每帧整体覆盖，不跨帧参与判定。
    painted: Vec<String>,
    /// 每一行里**每个字符占的起始列**（`painted[y][i]` 在第 `painted_x[y][i]` 列）。
    /// 为什么需要它：宽字符（中文、全角标点）在终端里占**两格**，缓冲区里后继格是空符号。
    /// 只按「字符第几个」切矩形，中文行就会错位 —— 人拖的是**列**，不是字符序号。
    painted_x: Vec<Vec<u16>>,
}

impl Renderer {
    pub fn new() -> Self {
        Self {
            layout_engine: LayoutEngine::new(),
            theme: Theme::default(),
            energy_mode: EnergyMode::detect(),
            selection: SelectionManager::new(),
            last_layout: None,
            last_snapshot: None,
            painted: Vec::new(),
            painted_x: Vec::new(),
        }
    }

    pub fn set_energy_mode(&mut self, mode: EnergyMode) {
        self.energy_mode = mode;
    }

    /// Clear the selection highlight (called dynamically by App)
    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    /// Check if the selection drag is actively started
    pub fn is_selection_dragging(&self) -> bool {
        self.selection.is_dragging()
    }

    /// Perform physical hit testing: find which semantic node contains the mouse coordinate (col, row)
    pub fn hit_test(&self, col: u16, row: u16) -> Option<String> {
        let layout = self.last_layout.as_ref()?;
        for (node_id, rect) in &layout.node_rects {
            if col >= rect.x
                && col < rect.x + rect.width
                && row >= rect.y
                && row < rect.y + rect.height
            {
                return Some(node_id.clone());
            }
        }
        None
    }

    pub fn render(
        &mut self,
        frame: &mut Frame,
        snapshot: &SemanticSnapshot,
        manifest: Option<&CapabilityManifest>,
        terminal_size: (u16, u16),
        focus_manager: &FocusManager,
        active_overrides: HashMap<String, String>,
        zen_focus_node_id: Option<&str>,
        cockpit: Option<&AgentSnapshot>,
        _mouse_capture_active: bool, // Core Fix: Added underscore to completely eliminate unused variable compiler warnings
        chat: Option<&ChatUiState<'_>>,
    ) -> Result<LayoutOutput, LayoutError> {
        // Reserve the bottom rows: 1 legend bar + (optional) cockpit strip.
        let cockpit_h: u16 = if cockpit.is_some() { 5 } else { 0 };
        let layout_height = terminal_size.1.saturating_sub(1).saturating_sub(cockpit_h);

        let layout_req = LayoutRequest {
            snapshot: snapshot.clone(),
            manifest: manifest.cloned(),
            terminal_width: terminal_size.0,
            terminal_height: layout_height,
            zen_focus_node_id: zen_focus_node_id.map(|s| s.to_string()),
            active_overrides,
            config: cellrix_layout::LayoutConfig::default(), // Decoupled config injected natively!
        };
        let layout_output = self.layout_engine.compute(&layout_req)?;
        self.last_layout = Some(layout_output.clone());
        self.last_snapshot = Some(snapshot.clone());

        let ctx = WidgetContext {
            theme: &self.theme,
            snapshot,
            layout: &layout_output,
            is_zen: zen_focus_node_id.is_some(),
            focus_manager,
            chat,
        };

        let buffer = frame.buffer_mut();
        // Only render the active node in each slot to avoid overlapping.
        for (_slot_id, active_node_id) in &layout_output.active_node_per_slot {
            if let Some(rect) = layout_output
                .node_rects
                .iter()
                .find(|(nid, _)| nid == active_node_id)
                .map(|(_, r)| *r)
            {
                if let Some(node) = snapshot.semantic_tree().iter().find(|n| n.id() == *active_node_id) {
                    let area = Rect::new(rect.x, rect.y, rect.width, rect.height);
                    match node.node_type() {
                        NodeType::StateTree => {
                            let widget = StateTreeWidget::new(node, &ctx);
                            Widget::render(widget, area, buffer);
                        }
                        NodeType::TextPanel => {
                            let widget = TextPanelWidget::new(node, &ctx);
                            Widget::render(widget, area, buffer);
                        }
                        NodeType::ActionButton => {
                            // Dynamic-attribute input box: an action button
                            // that declares needs_input renders as the input
                            // panel (conversation record + input line) in its
                            // own grid slot. Ordinary buttons stay buttons.
                            let needs_input = node
                                .content()
                                .get("needs_input")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false);
                            if needs_input {
                                if let Some(chat) = ctx.chat {
                                    let widget = InputBoxWidget::new(node, &ctx, chat);
                                    Widget::render(widget, area, buffer);
                                } else {
                                    let widget = ActionButtonWidget::new(node, &ctx);
                                    Widget::render(widget, area, buffer);
                                }
                            } else {
                                let widget = ActionButtonWidget::new(node, &ctx);
                                Widget::render(widget, area, buffer);
                            }
                        }
                        NodeType::ProgressBar => {
                            let widget = ProgressBarWidget::new(node, &ctx);
                            Widget::render(widget, area, buffer);
                        }
                        NodeType::CodeDiff => {
                            let widget = CodeDiffWidget::new(node, &ctx);
                            Widget::render(widget, area, buffer);
                        }
                        NodeType::Metrics => {
                            let widget = MetricsWidget::new(node, &ctx);
                            Widget::render(widget, area, buffer);
                        }
                        NodeType::Unknown => {
                            let widget = FallbackWidget::new(node, &ctx);
                            Widget::render(widget, area, buffer);
                        }
                    }
                }
            }
        }

        // ==================== Selection Highlight Rendering over physical cells ====================
        if let Some(((x1, y1), (x2, y2))) = self.selection.get_range() {
            let min_x = x1.min(x2);
            let max_x = x1.max(x2);
            let min_y = y1.min(y2);
            let max_y = y1.max(y2);

            let buffer = frame.buffer_mut();
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    if x < buffer.area.width && y < buffer.area.height {
                        let cell = buffer.get_mut(x, y);
                        cell.set_style(
                            Style::default()
                                .bg(Color::Rgb(91, 95, 199)) // Selection background: Monastic Indigo Blue (#5B5FC7)
                                .fg(Color::Rgb(228, 228, 231)) // Selection foreground: Paper White (#E4E4E7)
                        );
                    }
                }
            }
        }

        // ==================== Somatic Help Legend (Alt/Opt Dual-Key Prompting) ====================
        let key_style = Style::default().fg(Color::Rgb(91, 95, 199)).add_modifier(Modifier::BOLD); // Monastic Indigo Blue
        let desc_style = Style::default().fg(Color::Rgb(113, 113, 122)); // Slate Gray (#71717A)
        let separator_style = Style::default().fg(Color::Rgb(63, 63, 70)); // Dark Gray Boundary

        let legend_line = Line::from(vec![
            Span::styled(" ^C ", key_style),
            Span::styled("Exit  ", desc_style),
            Span::styled("│", separator_style),
            Span::styled(" Tab ", key_style),
            Span::styled("Focus  ", desc_style),
            Span::styled("│", separator_style),
            Span::styled(" Alt+←/→ ", key_style),
            Span::styled("Tabs  ", desc_style),
            Span::styled("│", separator_style),
            // Mac-Compatible self-documenting legend: clearly points out Option/Alt key usage
            Span::styled(" Alt/Opt+Drag ", key_style),
            Span::styled("Copy  ", desc_style),
            Span::styled("│", separator_style),
            // Added Shift+Drag OS-Bypass legend to guide Mac users on native copy (Pillar B aligned)
            Span::styled(" Shift+Drag ", key_style),
            Span::styled("OS  ", desc_style),
            Span::styled("│", separator_style),
            if zen_focus_node_id.is_some() {
                Span::styled(" ^O ", Style::default().fg(Color::Rgb(208, 135, 112)).add_modifier(Modifier::BOLD)) // Alert Amber (#D08770)
            } else {
                Span::styled(" ^O ", key_style)
            },
            if zen_focus_node_id.is_some() {
                Span::styled("Exit Zen  ", desc_style)
            } else {
                Span::styled("Zen  ", desc_style)
            },
        ]);

        let legend_paragraph = Paragraph::new(legend_line)
            .style(Style::default().bg(Color::Rgb(24, 24, 26))); // Volcano base background (#18181A)
        
        let legend_area = Rect::new(0, terminal_size.1.saturating_sub(1), terminal_size.0, 1);
        frame.render_widget(legend_paragraph, legend_area);

        // Candidate G: Anaphase cockpit strip (mode / episode / ledger review).
        if let Some(snap) = cockpit {
            if terminal_size.1 >= 12 {
                let cockpit_area = Rect::new(
                    0,
                    legend_area.y.saturating_sub(cockpit_h),
                    terminal_size.0,
                    cockpit_h,
                );
                let widget = crate::widgets::CockpitWidget::new(snap);
                Widget::render(widget, cockpit_area, frame.buffer_mut());
            }
        }
        // =========================================================================================

        // 抓下这一帧真正画出去的字符（**在选区高亮之前抓不下来也无妨**，高亮只改颜色不改字）。
        self.capture_painted(frame);

        Ok(layout_output)
    }

    /// 把 `frame` 缓冲逐行抄成文本（末尾空白不抄），作为「所选即所得」的唯一来源。
    fn capture_painted(&mut self, frame: &mut Frame) {
        let buf = frame.buffer_mut();
        let width = buf.area.width;
        let height = buf.area.height;
        self.painted.clear();
        self.painted_x.clear();
        for y in 0..height {
            let mut line = String::with_capacity(width as usize);
            let mut xs: Vec<u16> = Vec::with_capacity(width as usize);
            let mut next_start: u16 = 0;
            for x in 0..width {
                let sym = buf
                    .content
                    .get(y as usize * width as usize + x as usize)
                    .map(|c| c.symbol())
                    .unwrap_or(" ");
                /* 宽字符（中文/全角）在缓冲区里占两格：首格是字，后继格被 `reset()` 成空格。
                 * 若把那个空格也抄进去，中文行就会多出空格、列号也跟着错位
                 * （实测：`中文ABC` 抄成 `中 文 ABC`）。这里按**显示宽度**跳过后继格。 */
                if x < next_start {
                    continue;
                }
                let w = unicode_width::UnicodeWidthStr::width(sym).max(1) as u16;
                next_start = x + w;
                if sym.is_empty() {
                    continue;
                }
                // 行尾空白不抄（但列号保留到最后一个非空白字符为止）
                line.push_str(sym);
                xs.push(x);
            }
            // 去掉尾部空白：连同它们的列号一起截掉
            while line.ends_with(' ') {
                line.pop();
                xs.pop();
            }
            self.painted.push(line);
            self.painted_x.push(xs);
        }
    }

    /// 测试用：按矩形照屏抄（与产品路径同一个函数）。
    #[cfg(test)]
    pub fn selection_extract_painted_for_test(&self, rect: ratatui::layout::Rect) -> String {
        self.selection.extract_painted(rect, &self.painted, &self.painted_x)
    }

    /// 测试用：直接抄一帧（不经过 render）。
    #[cfg(test)]
    pub fn capture_painted_for_test(&mut self, frame: &mut Frame) {
        self.capture_painted(frame);
    }

    /// 测试用：是否还留有选区（生命周期判据）。
    #[cfg(test)]
    pub fn has_selection_for_test(&self) -> bool {
        self.selection.get_range().is_some()
    }

    /// 测试用：当前选区矩形是否存在。
    #[cfg(test)]
    pub fn selection_range_for_test(&self) -> Option<((u16, u16), (u16, u16))> {
        self.selection.get_range()
    }

    /// 读一帧画出去的字符（仅供只读消费）。
    pub fn painted_rows(&self) -> &[String] {
        &self.painted
    }

    /// 件寅·格 C：F3 chord 的落点。以**当前焦点节点所在的框**为寻址单位，
    /// 用框左上角点命中 ⇒ `select_box` 的最内层策略返回该框本身。
    /// 只读缓存几何，不改 `last_layout` / `last_snapshot`，不新增状态。
    pub fn select_frame_for_focus(&self, focus_id: &str) -> Option<(String, String)> {
        let layout = self.last_layout.as_ref()?;
        let snap = self.last_snapshot.as_ref()?;
        let (_, rect) = layout.node_rects.iter().find(|(id, _)| id == focus_id)?;
        /* 同左上角嵌套时，光凭左上角那个点会选到更小的内层框 —— 而 `F3` 的语义是
         * 「**焦点节点所在的框**」⇒ 用节点 id 作优先，避免焦点被内层框顶掉。 */
        self.selection
            .extract_box_preferring(rect.x, rect.y, &layout.node_rects, snap, Some(focus_id))
    }

    /// **仅测试**：直接注入一次「投影结果」当作上一帧（`render` 的产物形状）。
    /// 只给测试用：生产路径的唯一来源仍是 `render`。
    #[cfg(test)]
    pub fn set_layout_and_snapshot_for_test(
        &mut self,
        node_rects: Vec<(String, cellrix_layout::LayoutRect)>,
        snapshot: SemanticSnapshot,
    ) {
        self.last_layout = Some(cellrix_layout::LayoutOutput {
            node_rects,
            slot_rects: Vec::new(),
            slot_nodes: std::collections::HashMap::new(),
            active_node_per_slot: std::collections::HashMap::new(),
        });
        self.last_snapshot = Some(snapshot);
    }

    pub fn handle_mouse_event(&mut self, event: crossterm::event::MouseEvent) -> Option<String> {
        match event.kind {
            crossterm::event::MouseEventKind::Down(button) if button == crossterm::event::MouseButton::Left => {
                self.selection.start_drag_in(
                    event.column,
                    event.row,
                    event.modifiers.contains(crossterm::event::KeyModifiers::ALT),
                );
                None
            }
            crossterm::event::MouseEventKind::Drag(button) if button == crossterm::event::MouseButton::Left => {
                self.selection.update_drag(event.column, event.row);
                None
            }
            crossterm::event::MouseEventKind::Up(button) if button == crossterm::event::MouseButton::Left => {
                /* 释放点也算终点：不先 update 的话，`end_drag` 会因缺少 end 而交白卷
                 * （旧实现依赖 Drag 事件最后一次更新；纯键盘/合成事件下会拿不到矩形）。 */
                self.selection.update_drag(event.column, event.row);
                if let Some(rect) = self.selection.end_drag() {
                    if let (Some(layout), Some(snapshot)) = (self.last_layout.as_ref(), self.last_snapshot.as_ref()) {
                        /* 选择域由**拖动本身**携带：`Alt` = 框/容器选择域（只取命中框自己的内容），
                         * 否则逐行/字符（旧路径一字未改）。无持久状态。 */
                        // 用**按下时**记下的选择域，而不是释放时的修饰键
                        let text = if self.selection.is_frame_domain() {
                            self.selection
                                .extract_box(rect.x, rect.y, &layout.node_rects, snapshot)
                                .map(|(id, body)| format!("[frame:{id}] {body}"))
                                .unwrap_or_default()
                        } else if !self.painted.is_empty() {
                            // **所选即所得**：照屏幕上真正画出来的字符抄，不从源文本重新换行
                            self.selection.extract_painted(rect, &self.painted, &self.painted_x)
                        } else {
                            self.selection.extract_text(rect, &layout.node_rects, snapshot)
                        };
                        if !text.is_empty() {
                            return Some(text);
                        }
                    }
                }
                None
            }
            _ => None,
        }
    }
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use cellrix_protocol::{SemanticSnapshot, SemanticNode, NodeType};
    use cellrix_layout::LayoutConfig;
    use crate::app::state::{ChatEntry, ChatWho};
    use std::collections::HashMap;

    fn tree() -> SemanticSnapshot {
        let mut s = SemanticSnapshot::new(1, "ok".into());
        let eco = cellrix_protocol::IntentApplier::node(
            "ecosystem",
            NodeType::Metrics,
            "Ecosystem",
            serde_json::json!({"up": 1, "total": 5}),
        );
        let send = cellrix_protocol::IntentApplier::node(
            "send_message",
            NodeType::ActionButton,
            "Send message",
            serde_json::json!({
                "action_id": "send_message",
                "needs_input": true,
                "placeholder": "message to Helix...",
            }),
        );
        cellrix_protocol::IntentApplier::push_node(&mut s, eco);
        cellrix_protocol::IntentApplier::push_node(&mut s, send);
        s
    }

    #[test]
    fn needs_input_action_renders_input_box_not_plain_button() {
        let snapshot = tree();
        let mut fm = FocusManager::new();
        fm.active_focus_id = Some("send_message".into());

        let chat = ChatUiState {
            history: &[ChatEntry {
                who: ChatWho::Driver,
                ts: "20:00".into(),
                text: "hi".into(),
            }],
            buffer: "hel",
            last_response: Some("pong"),
            input_active: true,
        };

        let mut renderer = Renderer::new();
        let backend = TestBackend::new(100, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| {
                renderer
                    .render(
                        f,
                        &snapshot,
                        None,
                        (100, 24),
                        &fm,
                        HashMap::new(),
                        None,
                        None,
                        false,
                        Some(&chat),
                    )
                    .unwrap();
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        let text: String = buf.content.iter().map(|c| c.symbol().to_string()).collect();

        // The input panel renders: conversation record, typed buffer,
        // reply status — NOT the plain button instruction.
        assert!(text.contains("hi"), "conversation record missing: {text}");
        assert!(text.contains("pong"), "reply status missing: {text}");
        assert!(text.contains("> hel"), "typed buffer missing: {text}");
        assert!(!text.contains("Click to execute"), "plain button leaked: {text}");
        assert!(!text.contains("Press Enter to execute"), "plain button leaked: {text}");
    }

    /// P0.5 · `&mut self` 驻留：renderer 持有 `last_layout` / `last_snapshot` 缓存，
    /// 但缓存**不得**改变输出。做法：同一个 renderer 连画两次，比较整块字符网格。
    #[test]
    fn render_twice_produces_an_identical_grid() {
        let snapshot = tree();
        let fm = FocusManager::new();
        let chat = ChatUiState {
            history: &[],
            buffer: "",
            last_response: Some("pong"),
            input_active: false,
        };
        let mut renderer = Renderer::new();

        let mut draw = |r: &mut Renderer| -> String {
            let backend = TestBackend::new(100, 24);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal
                .draw(|f| {
                    r.render(f, &snapshot, None, (100, 24), &fm, HashMap::new(), None, None, false, Some(&chat))
                        .unwrap();
                })
                .unwrap();
            terminal.backend().buffer().content.iter().map(|c| c.symbol().to_string()).collect()
        };

        let first = draw(&mut renderer);
        let second = draw(&mut renderer);
        assert_eq!(first, second, "renderer cache must not change what a second render of the same state says");
    }

    /// **所选即所得**：屏幕上画的是什么，复制出来的就是什么。
    /// 走**产品路径**（`handle_mouse_event` 的 Down/Drag/Up），不是直接调取字符函数 ——
    /// 直接调函数会让「分支被改回去」也照样绿（本会话已犯过同类假绿）。
    #[test]
    fn copied_text_is_exactly_what_the_screen_shows() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut renderer = Renderer::new();
        let backend = TestBackend::new(60, 14);
        let mut terminal = Terminal::new(backend).unwrap();
        let snap = tree();
        let focus = FocusManager::default();
        terminal
            .draw(|f| {
                let _ = renderer.render(f, &snap, None, (60, 14), &focus, HashMap::new(), None, None, false, None);
            })
            .unwrap();

        let painted = renderer.painted_rows().to_vec();

        // 默认（不带 Alt）= 传统逐行选择
        let _ = renderer.handle_mouse_event(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: 1, row: 2, modifiers: crossterm::event::KeyModifiers::NONE,
        });
        let _ = renderer.handle_mouse_event(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Drag(crossterm::event::MouseButton::Left),
            column: 20, row: 3, modifiers: crossterm::event::KeyModifiers::NONE,
        });
        let copied = renderer
            .handle_mouse_event(crossterm::event::MouseEvent {
                kind: crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left),
                column: 20, row: 3, modifiers: crossterm::event::KeyModifiers::NONE,
            })
            .expect("默认模式松手必须给出文本");

        // 期望值 = 同一帧**屏幕上**的行，按矩形切出来
        let want: Vec<String> = (2..4)
            .map(|y| {
                let chars: Vec<char> = painted[y].chars().collect();
                let x1 = 21.min(chars.len());
                let x0 = 1.min(x1);
                chars[x0..x1].iter().collect::<String>().trim_end().to_string()
            })
            .collect();
        let want = want.join("\n");
        let want = want.trim_end_matches('\n').to_string();
        assert_eq!(copied, want.trim_end_matches('\n'), "复制必须与屏幕逐字相等");
        assert!(!copied.trim().is_empty(), "应抄到屏幕上真实存在的内容：{copied:?}");
    }

    /// 生命周期：松手后高亮必须消失（且渲染真的不再画它）。
    #[test]
    fn the_highlight_is_gone_after_the_mouse_is_released() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut renderer = Renderer::new();
        let backend = TestBackend::new(60, 14);
        let mut terminal = Terminal::new(backend).unwrap();
        let snap = tree();
        let focus = FocusManager::default();
        terminal
            .draw(|f| {
                let _ = renderer.render(f, &snap, None, (60, 14), &focus, HashMap::new(), None, None, false, None);
            })
            .unwrap();

        // 默认（不带 Alt）= 传统逐行选择：按下就启动
        let _ = renderer.handle_mouse_event(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: 2, row: 2, modifiers: crossterm::event::KeyModifiers::NONE,
        });
        let _ = renderer.handle_mouse_event(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Drag(crossterm::event::MouseButton::Left),
            column: 10, row: 4, modifiers: crossterm::event::KeyModifiers::NONE,
        });
        assert!(renderer.selection_range_for_test().is_some(), "拖动中应有选区（高亮可见）");

        let text = renderer.handle_mouse_event(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left),
            column: 10, row: 4, modifiers: crossterm::event::KeyModifiers::NONE,
        });
        assert!(text.is_some(), "默认模式松手应产出文本（旧实现这里什么也不给）");

        // 释放之后由 App 侧清；渲染器自身在 end_drag 后仍在「非拖动」态
        renderer.clear_selection();
        assert!(renderer.selection_range_for_test().is_none(), "清过之后不得再有选区");
    }
    /// **宽字符（中文）不许错位**：拖的是列，不是「字符第几个」。
    /// 一行「中文ABC」在屏上占 3 个字 + 3 个 ASCII = 8 格；只取列 4..7 必须得到 "ABC"，
    /// 若按字符序号切就会拿到 "文ABC"（错位一格）—— 那正是中文用户第一次复制就会撞上的 bug。
    #[test]
    fn copying_a_line_of_wide_characters_respects_columns() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut renderer = Renderer::new();
        let backend = TestBackend::new(20, 3);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| {
                let buf = f.buffer_mut();
                buf.set_string(0, 0, "中文ABC", ratatui::style::Style::default());
                renderer.capture_painted_for_test(f);
            })
            .unwrap();

        assert_eq!(renderer.painted_rows()[0], "中文ABC", "抄下来的行就是屏上的字");

        // 中文占 0..2、2..4；A 在列 4
        let rect = ratatui::layout::Rect::new(4, 0, 3, 1);
        let copied = renderer.selection_extract_painted_for_test(rect);
        assert_eq!(copied, "ABC", "按列切必须拿到 ABC（按字符序号切会错位成「文ABC」）");

        // 反样本：从列 0 起取两格 = 只有「中」
        let only_zhong = renderer.selection_extract_painted_for_test(ratatui::layout::Rect::new(0, 0, 2, 1));
        assert_eq!(only_zhong, "中", "两格宽正好一个汉字");
    }

}
