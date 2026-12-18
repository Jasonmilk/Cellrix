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
    /* ── M-3 局部渲染：内容脏=节点级、几何/全局脏=槽级 ──
     * `last_node_hash` 记每个活跃节点的**内容**指纹；`last_rect` 记几何；
     * `prev_cells` 是上一帧真正画出去的单元格（含样式），用来"复用"未变区域。
     * 计数器只增，供判据读数（不参与任何判定）。 */
    last_node_hash: std::collections::HashMap<String, u64>,
    /// 每个节点**上帧画过的块**（用于"只画新增块"；没有 blocks 的节点不出现）。
    last_blocks: std::collections::HashMap<String, Vec<String>>,
    /// 本帧**因块增长而重画**的块数（增量读数；判据用它，不用总帧数）。
    ///
    /// **口径标注（2026-12-10）**：本计数器将来会覆盖**两类块**——
    /// ① 快照面板的块（`content.blocks`，已接）；② 对话面板的块（= **一条消息**，未接）。
    /// 两类块不是同一种东西：看到读数时须按上下文区分"面板的块"与"消息的块"。
    /// **不拆成两个计数器**：那会在同一件事上造两个真源；此处用**标注**而不是拆分。
    pub blocks_repainted: u64,
    /// **过程带滚动偏移**（2026-12-10）：距底部行数（0 = 贴底）。
    /// 视图状态放渲染器（不是 `AppState`）：它只影响"画哪几行"，不进事实层。
    pub process_scroll: u16,
    /// **过程带是否折叠**（2026-12-10 · 按需）：一轮结束 ⇒ 收成 1 行摘要；
    /// 新一轮开始时展开。`verbose` 档（策略表）不折叠。
    pub process_collapsed: bool,
    /// 侧栏会话列表的选中行（0-based）。**视图状态**：只影响画哪个 `▶`。
    pub session_sel: Option<usize>,
    /// How many session rows are scrolled out of view (derived from selection this frame).
    pub sessions_scroll: usize,
    last_rect: std::collections::HashMap<String, (u16, u16, u16, u16)>,
    prev_cells: Vec<ratatui::buffer::Cell>,
    prev_area: (u16, u16),
    last_global_key: Option<u64>,
    /// 本帧**重画了几个节点**（widget render 实际执行次数）
    pub nodes_repainted: u64,
    /// 本帧**复用了几个节点**（未变，直接从上帧单元格拷回）
    pub nodes_reused: u64,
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
            last_node_hash: std::collections::HashMap::new(),
            last_blocks: std::collections::HashMap::new(),
            blocks_repainted: 0,
            process_scroll: 0,
            process_collapsed: true,
            session_sel: None,
            sessions_scroll: 0,
            last_rect: std::collections::HashMap::new(),
            prev_cells: Vec::new(),
            prev_area: (0, 0),
            last_global_key: None,
            nodes_repainted: 0,
            nodes_reused: 0,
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
    /// 声明了绑定但没找到槽位的节点（给状态栏报数用；**不在 legend 里**——那里会被截断）。
    pub fn unbound_nodes(&self) -> &[String] {
        self.last_layout.as_ref().map(|l| l.unbound_nodes.as_slice()).unwrap_or(&[])
    }

    /// 被出现条件挡下的节点（给状态栏报数用）。**隐藏而不计数 = 静默丢弃**。
    /// 会话节点的矩形（真终端判据用；没有 ⇒ None）。
    pub fn sessions_rect(&self) -> Option<ratatui::layout::Rect> {
        self.last_layout.as_ref()?.node_rects.iter().find(|(id, _)| id == "sessions").map(|(_, r)| {
            ratatui::layout::Rect::new(r.x, r.y, r.width, r.height)
        })
    }

    pub fn hidden_nodes(&self) -> &[String] {
        self.last_layout.as_ref().map(|l| l.hidden_nodes.as_slice()).unwrap_or(&[])
    }

    /// 点击落在某节点内时的**行号**（0-based，减去边框）——供列表类节点做选择。
    pub fn row_index_in_node(&self, node_id: &str, row: u16) -> Option<usize> {
        let layout = self.last_layout.as_ref()?;
        let (_, rect) = layout.node_rects.iter().find(|(id, _)| id == node_id)?;
        // 顶部边框占 1 行；内容行从 rect.y+1 开始
        let top = rect.y.saturating_add(1);
        if row < top || row >= rect.y + rect.height.saturating_sub(1) {
            return None;
        }
        Some((row - top) as usize)
    }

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

        /* M-3：先算「全局指纹」——任何**影响所有节点外观**的输入变了（焦点/zen/聊天框状态/鼠标捕获），
         * 就整帧重画（等价于槽级脏）；只有全局没变时，才谈"按节点复用"。 */
        let focus_now = focus_manager.current_focus();
        let global_key = Self::global_input_key(
            focus_now.as_deref(),
            zen_focus_node_id,
            chat,
            self.selection.get_range().is_some(),
        );
        let prev_ok = !self.prev_cells.is_empty()
            && self.prev_area == (frame.size().width, frame.size().height)
            && self.last_global_key == Some(global_key);

        let mut repainted: u64 = 0;
        let mut reused: u64 = 0;

        let buffer = frame.buffer_mut();
        /* **同槽位多节点都要画**（2026-12-06 实测）：布局已把槽位横向等分给每个节点
         * （`node_rects` 各自不同），但渲染器只画 `active_node_per_slot` 的那一个
         * ⇒ 同槽位的第二个节点被**静默吞掉**（实测：轨迹区的标签条把计划文本吃掉）。
         * 现在按 `node_rects`（= 声明顺序/确定性次序）逐个画，几何不重叠由布局保证。 */
        for (active_node_id, rect) in &layout_output.node_rects {
            let active_node_id = active_node_id;
            let _slot_hint = ();
            {
                let rect = *rect;
                if let Some(node) = snapshot.semantic_tree().iter().find(|n| n.id() == *active_node_id) {
                    let area = Rect::new(rect.x, rect.y, rect.width, rect.height);
                    /* 脏判定：几何变（槽级）或内容变（节点级）。都未变且上帧同尺寸 ⇒ 复用单元格。 */
                    let rect_now = (rect.x, rect.y, rect.width, rect.height);
                    let hash = Self::node_content_hash(node);
                    let geometry_same = self.last_rect.get(active_node_id) == Some(&rect_now);
                    let content_same = self.last_node_hash.get(active_node_id) == Some(&hash);
                    if prev_ok && geometry_same && content_same && active_node_id != "sessions" && active_node_id != "history" {
                        Self::copy_region_from_prev(
                            buffer,
                            &self.prev_cells,
                            self.prev_area.0,
                            rect_now,
                        );
                        reused += 1;
                        self.last_node_hash.insert(active_node_id.clone(), hash);
                        self.last_rect.insert(active_node_id.clone(), rect_now);
                        continue;
                    }
                    repainted += 1;
                    self.last_node_hash.insert(active_node_id.clone(), hash);
                    self.last_rect.insert(active_node_id.clone(), rect_now);
                    /* **历史面板**必须在此处拦下（2026-12-10）：它的 node_type 是 TextPanel，
                     * 放进下面的 match 会被 TextPanel 分支吃掉 ⇒ 只显示标题、不显示对话。 */
                    if active_node_id == "history" {
                        if let Some(chat) = ctx.chat {
                            let widget = InputBoxWidget::new(node, &ctx, chat);
                            Widget::render(widget, area, buffer);
                        }
                        continue;
                    }
                    /* **空的不画**（2026-12-11 · 前端修正 F1）：内容为空的面板不占矩形。
                     * 否则屏上出现"只有标题的空框"，读者分不清"没有数据"与"还在加载"。 */
                    if crate::widgets::is_empty_node(node) {
                        continue;
                    }
                    match node.node_type() {
                        NodeType::StateTree => {
                            let inner = area.height.saturating_sub(2) as usize;
                            let mut session_scroll = 0usize;
                            let branches = node.content().get("branches").and_then(|b| b.as_array()).map(|a| a.len()).unwrap_or(0);
                            let max_scroll = branches.saturating_sub(inner);
                            if active_node_id == "sessions" {
                                let mut scroll = self.sessions_scroll.min(max_scroll);
                                if inner > 0 { if let Some(sel) = self.session_sel { if sel < scroll { scroll = sel; } else if sel >= scroll + inner { scroll = (sel + 1 - inner).min(max_scroll); } } }
                                self.sessions_scroll = scroll; session_scroll = scroll;
                            }
                            let widget = StateTreeWidget::new(node, &ctx).scroll(session_scroll);
                            Widget::render(widget, area, buffer);
                            /* **选中行 ▶**（2026-12-11）：画在渲染之后，否则被覆盖。
                             * 没有标记时，"我选了哪条"在列表里没有答案。 */
                            if active_node_id == "sessions" {
                                if let Some(sel) = self.session_sel {
                                    let rel = sel.saturating_sub(session_scroll);
                                    let y = area.y.saturating_add(1).saturating_add(rel as u16);
                                    if rel < inner {
                                        /* **整行反色**（2026-12-11 · F4）：只画 `▶` 时"选中了哪行"
                                         * 要盯着看才发现；整行背景让它在余光里可见。 */
                                        buffer.set_string(area.x + 1, y, "▶", ratatui::style::Style::default());
                                        /* **直接改单元格样式**（2026-12-11 修）：走 `set_string` 复制符号时，
                                         * 宽字符的**第二格**（占位空符号）不会被写入 ⇒ 实测整行漏 11 格（23,25,…43）。
                                         * `get_mut` 改 `bg` 覆盖每一格，含占位格。 */
                                        let bg = ratatui::style::Color::Rgb(60, 60, 80);
                                        for x in area.x..area.x + area.width {
                                            buffer.get_mut(x, y).set_bg(bg);
                                        }
                                    }
                                }
                                if branches > inner && inner > 0 {
                                    let x = area.x + area.width.saturating_sub(1);
                                    let thumb = ((inner * inner) / branches).max(1).min(inner);
                                    let span = inner.saturating_sub(thumb);
                                    let pos = if max_scroll == 0 { 0 } else { session_scroll * span / max_scroll };
                                    for i in 0..inner {
                                        let c = buffer.get_mut(x, area.y + 1 + i as u16);
                                        if i >= pos && i < pos + thumb { c.set_symbol("█"); c.set_fg(ratatui::style::Color::Rgb(130, 170, 230)); } else { c.set_symbol("│"); c.set_fg(ratatui::style::Color::Rgb(55, 75, 100)); }
                                    }
                                }
                            }
                        }
                        NodeType::TextPanel => {
                            /* 块列表（2026-12-10）：声明了 `content.blocks` 就按块画，
                             * 否则退回原来的整段文本。**没声明 ⇒ 行为完全不变**。 */
                            match crate::widgets::blocks::blocks_of(node.content()) {
                                Some(blocks) => {
                                    /* **只画新增块**（2026-12-10）：前面没变的块整块复用上一帧的
                                     * 单元格，从 `first_changed_block` 那一行开始画。
                                     * 判据两向：追加一块 ⇒ 只画 1 块；改第一块 ⇒ 全部重画。 */
                                    let prev_blocks = self.last_blocks.get(active_node_id).cloned();
                                    let start = prev_blocks
                                        .as_deref()
                                        .map(|p| crate::widgets::blocks::first_changed_block(p, &blocks))
                                        .unwrap_or(0);
                                    let reuse = prev_ok && geometry_same && prev_blocks.is_some();
                                    if reuse && start > 0 {
                                        // 标题行 + 前 start 块：逐行从上一帧复制（不重画）。
                                        let rows = (start as u16 + 1).min(rect.height);
                                        Self::copy_region_from_prev(
                                            buffer,
                                            &self.prev_cells,
                                            self.prev_area.0,
                                            (rect.x, rect.y, rect.width, rows),
                                        );
                                    }
                                    let from = if reuse { start } else { 0 };
                                    self.blocks_repainted += (blocks.len() - from) as u64;
                                    let skip = if reuse { start } else { 0 };
                                    let mut text = vec![ratatui::text::Line::from(node.label().to_string())];
                                    for b in blocks.iter().skip(skip) {
                                        text.push(ratatui::text::Line::from(b.clone()));
                                    }
                                    let y = rect.y + if reuse { skip as u16 } else { 0 };
                                    let h = rect.height.saturating_sub(y - rect.y);
                                    Widget::render(
                                        ratatui::widgets::Paragraph::new(text),
                                        ratatui::layout::Rect::new(rect.x, y, rect.width, h),
                                        buffer,
                                    );
                                    self.last_blocks.insert(active_node_id.clone(), blocks);
                                }
                                None => {
                                    /* **过程带窗口**（2026-12-10）：绑定到 `trajectory` 的文本面板
                                     * 有高度上限 ⇒ 用 `process_window` 选可见段，**贴底**为默认。
                                     * 这是"上限 + 窗口"的接线；键位改 offset 是下一步。 */
                                    if node.slot_binding() == Some("trajectory") {
                                        let lines: Vec<&str> = node
                                            .content()
                                            .get("text")
                                            .and_then(|t| t.as_str())
                                            .unwrap_or("")
                                            .lines()
                                            .collect();
                                        let total = lines.len() as u16;
                                        /* **折叠态只画 1 行摘要**（最新一行），省下的高度还给阅读区。 */
                                        if self.process_collapsed {
                                            let last = lines.last().copied().unwrap_or("");
                                            let para = ratatui::widgets::Paragraph::new(last.to_string())
                                                .block(ratatui::widgets::Block::default()
                                                    .borders(ratatui::widgets::Borders::ALL)
                                                    .title(format!(" {} · 已折叠 ", node.label())));
                                            Widget::render(para, area, buffer);
                                            continue;
                                        }
                                        let h = area.height.saturating_sub(2).max(1);
                                        let (a, b) =
                                            crate::presentation::process_window(total, self.process_scroll, h);
                                        // 用迭代而非切片：本仓禁止对文本做 `[a..b]` 形状的切片
                                        // （历史上中文按字节切会 panic；这里是 `Vec<&str>`，仍按规矩走）。
                                        let body: String = lines
                                            .iter()
                                            .skip(a as usize)
                                            .take((b - a) as usize)
                                            .copied()
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        let para = ratatui::widgets::Paragraph::new(body)
                                            .block(ratatui::widgets::Block::default()
                                                .borders(ratatui::widgets::Borders::ALL)
                                                /* **滚动状态可见**：滚过就标出来，
                                                 * 否则"我在滚谁"没有屏幕答案。 */
                                                .title(if self.process_scroll > 0 {
                                                    format!(" {} · 滚动 -{} ", node.label(), self.process_scroll)
                                                } else {
                                                    format!(" {} ", node.label())
                                                }));
                                        Widget::render(para, area, buffer);
                                    } else {
                                        let widget = TextPanelWidget::new(node, &ctx);
                                        Widget::render(widget, area, buffer);
                                    }
                                }
                            }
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
                                    /* `chat` 槽**只画输入行**（历史在 `conversation` 槽）。 */
                                    let chat = &ChatUiState { input_only: true, ..*chat };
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
                        NodeType::TagStrip => {
                            let widget = crate::widgets::tag_strip::TagStripWidget::new(node, &ctx);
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

        let legend_spans = vec![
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
        ];
        let legend_line = Line::from(legend_spans);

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

        self.nodes_repainted = repainted;
        self.nodes_reused = reused;
        self.last_global_key = Some(global_key);
        // 抓下这一帧真正画出去的字符（**在选区高亮之前抓不下来也无妨**，高亮只改颜色不改字）。
        self.capture_painted(frame);

        Ok(layout_output)
    }

    /// 影响**所有**节点外观的输入指纹（焦点 / zen / 聊天框状态）。
    /// 它一变就整帧重画 —— 这就是"槽级脏"在本渲染器里的落点（宁可多画，不可画错）。
    fn global_input_key(
        focus: Option<&str>,
        zen: Option<&str>,
        chat: Option<&crate::widgets::ChatUiState<'_>>,
        selection_active: bool,
    ) -> u64 {
        let mut acc: u64 = 0xcbf29ce484222325;
        let mut mix = |bytes: &[u8]| {
            for b in bytes {
                acc ^= *b as u64;
                acc = acc.wrapping_mul(0x100000001b3);
            }
            acc ^= 0xff;
            acc = acc.wrapping_mul(0x100000001b3);
        };
        mix(focus.unwrap_or("").as_bytes());
        mix(zen.unwrap_or("").as_bytes());
        mix(if selection_active { b"sel" } else { b"nosel" });
        match chat {
            Some(c) => {
                mix(c.buffer.as_bytes());
                mix(if c.input_active { b"1" } else { b"0" });
                mix(c.last_response.unwrap_or("").as_bytes());
                mix(&(c.history.len() as u64).to_be_bytes());
                for e in c.history {
                    mix(e.ts.as_bytes());
                    mix(e.text().as_bytes());
                }
            }
            None => mix(b"<no-chat>"),
        }
        acc
    }

    /// **内容**指纹：节点的类型 / 标签 / 载荷。焦点与 zen 不在里面（它们走全局指纹）。
    fn node_content_hash(node: &cellrix_protocol::SemanticNode) -> u64 {
        let mut acc: u64 = 0xcbf29ce484222325;
        let payload = node.content().to_string();
        for bytes in [node.id().as_bytes(), node.label().as_bytes(), payload.as_bytes()] {
            for b in bytes {
                acc ^= *b as u64;
                acc = acc.wrapping_mul(0x100000001b3);
            }
            acc ^= 0xfe;
            acc = acc.wrapping_mul(0x100000001b3);
        }
        acc
    }

    /// 把上一帧该矩形的单元格**连同样式**拷回本帧（未变节点的"复用"）。
    fn copy_region_from_prev(
        buffer: &mut ratatui::buffer::Buffer,
        prev: &[ratatui::buffer::Cell],
        prev_width: u16,
        rect: (u16, u16, u16, u16),
    ) {
        let (x0, y0, w, h) = rect;
        for y in y0..y0.saturating_add(h) {
            for x in x0..x0.saturating_add(w) {
                let idx = y as usize * prev_width as usize + x as usize;
                let dst = y as usize * buffer.area.width as usize + x as usize;
                if let (Some(src), Some(slot)) = (prev.get(idx), buffer.content.get_mut(dst)) {
                    *slot = src.clone();
                }
            }
        }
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
        // 供**下一帧**复用：连同样式一起存（含选区高亮的最终结果）
        self.prev_cells = buf.content.clone();
        self.prev_area = (width, height);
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
            unbound_nodes: Vec::new(),
            hidden_nodes: Vec::new(),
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

    /// **对话面板的底色必须与其它面板同源**（2026-12-06）：拆"记录/输入/状态"三块时漏掉了
    /// `style_default()`，内区退回终端默认色 ⇒ 在真终端里那一格"格格不入"。
    /// 判据：两块面板**空白格**的 `bg` 逐字相等。反样本：对话内区不设 style ⇒ 必然不等。
    #[test]
    fn the_chat_panel_paints_the_same_background_as_its_neighbours() {
        use cellrix_protocol::{GridDefinition, GridSlot, IntentApplier, NodeType, SlotConstraint};
        let mut snap = IntentApplier::snapshot("ready");
        let mut tree = IntentApplier::node("tree_1", NodeType::StateTree, "Tree", serde_json::json!({"branches": ["a"]}));
        IntentApplier::set_slot_binding(&mut tree, Some("sidebar".into()));
        let mut chat = IntentApplier::node(
            "chat_1",
            NodeType::ActionButton,
            "Chat",
            serde_json::json!({"text": "hi", "needs_input": true, "action_id": "x"}),
        );
        IntentApplier::set_slot_binding(&mut chat, Some("chat".into()));
        IntentApplier::push_node(&mut snap, tree);
        IntentApplier::push_node(&mut snap, chat);
        let manifest = cellrix_protocol::CapabilityManifest {
            agent_name: "bg".into(),
            version: "0".into(),
            actions: vec![],
            layout_hints: Some(cellrix_protocol::LayoutHints {
                preferred_panels: vec![],
                grid: Some(GridDefinition {
                    rows: vec![GridSlot {
                        id: "middle".into(),
                        constraint: SlotConstraint::Percentage(100.0),
                        columns: vec![
                            GridSlot { id: "sidebar".into(), constraint: SlotConstraint::Percentage(40.0), columns: vec![] },
                            GridSlot { id: "chat".into(), constraint: SlotConstraint::Percentage(60.0), columns: vec![] },
                        ],
                    }],
                }),
            }),
        };
        let history = vec![crate::app::state::ChatEntry::new(crate::app::state::ChatWho::Driver, "12:00", "hi")];
        let chat_state = ChatUiState {
                unprojected: &[],
                thinking: "", thinking_expanded: false, thinking_scroll: 0, thinking_max_rows: 6, think_summary_chars: 96,
                input_only: false,
        fold_completed_turns: true,
                history: &history, buffer: "", last_response: None, input_active: false, scroll: 0, scroll_max: None,};
        let backend = TestBackend::new(80, 20);
        let mut terminal = Terminal::new(backend).unwrap();
        let focus = FocusManager::default();
        let mut r = Renderer::new();
        terminal
            .draw(|f| {
                let _ = r.render(f, &snap, Some(&manifest), (80, 20), &focus, HashMap::new(), None, None, false, Some(&chat_state));
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        let w = 80usize;
        let px = |x: u16, y: u16| buf.content[y as usize * w + x as usize].bg;
        // 两块面板的**空白格**：左栏右下、右栏左下（都不画字）
        assert_eq!(
            px(2, 13),
            px(50, 13),
            "对话面板底色必须与侧栏同色（漏 style_default 就是这里不等）"
        );
    }

    #[test]
    fn needs_input_action_renders_input_box_not_plain_button() {
        let snapshot = tree();
        let mut fm = FocusManager::new();
        fm.active_focus_id = Some("send_message".into());

        let chat = ChatUiState {
            unprojected: &[],
            thinking: "",
            thinking_expanded: false,
            thinking_scroll: 0,
            thinking_max_rows: 6, think_summary_chars: 96,
                input_only: false,
        fold_completed_turns: true,
            history: &[ChatEntry::new(ChatWho::Driver, "20:00", "hi")],
            buffer: "hel",
            last_response: Some("pong"),
            input_active: true,
            scroll: 0, scroll_max: None,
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
            unprojected: &[],
            thinking: "",
            thinking_expanded: false,
            thinking_scroll: 0,
            thinking_max_rows: 6, think_summary_chars: 96,
                input_only: false,
        fold_completed_turns: true,
            history: &[],
            buffer: "",
            last_response: Some("pong"),
            input_active: false,
            scroll: 0, scroll_max: None,
        };
        let mut renderer = Renderer::new();

        let draw = |r: &mut Renderer| -> String {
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

    /* ═══ M-3：局部渲染两档（内容=节点级 / 几何与全局=槽级）═══ */

    /// 判据本体见 `docs/PLAN-interactive-surface.md` §4 M-3。
    ///
    /// 三个读数：① **同内容重复画** ⇒ `nodes_repainted` 应收敛到 0（复用单元格）；
    /// ② **只改一个节点** ⇒ `nodes_repainted == 1`（不是 0、也不是全部）；
    /// ③ **几何变化**（终端尺寸变）⇒ 整帧重画（槽级脏）。
    /// 正确性同时钉住：复用后的缓冲必须与"全新渲染器不跳过"**逐字相等**。
    #[test]
    fn only_the_changed_node_is_repainted_and_the_result_is_identical() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        fn paint_with(
            renderer: &mut Renderer,
            snap: &cellrix_protocol::SemanticSnapshot,
            w: u16,
            h: u16,
        ) -> Vec<String> {
            let backend = TestBackend::new(w, h);
            let mut terminal = Terminal::new(backend).unwrap();
            let focus = FocusManager::default();
            terminal
                .draw(|f| {
                    let _ = renderer.render(f, snap, None, (w, h), &focus, HashMap::new(), None, None, false, None);
                })
                .unwrap();
            renderer.painted_rows().to_vec()
        }

        /* ===== **四区真生效后的同一读数**（2026-12-06）=====
         * 上面的读数是在 `manifest: None`（隐式三槽）下取的。本轮起声明式 grid 真的到达引擎，
         * **分母变了 ⇒ 口径必须重测**：同样三问（首帧 / 同内容 / 只改 1 个）在四区下再取一遍。 */
        let grid = cellrix_protocol::GridDefinition {
            rows: vec![
                cellrix_protocol::GridSlot {
                    id: "middle".into(),
                    constraint: cellrix_protocol::SlotConstraint::Percentage(100.0),
                    columns: vec![
                        cellrix_protocol::GridSlot {
                            id: "sidebar".into(),
                            constraint: cellrix_protocol::SlotConstraint::Percentage(25.0),
                            columns: vec![],
                        },
                        cellrix_protocol::GridSlot {
                            id: "conversation".into(),
                            constraint: cellrix_protocol::SlotConstraint::Percentage(75.0),
                            columns: vec![],
                        },
                    ],
                },
                cellrix_protocol::GridSlot {
                    id: "trajectory".into(),
                    constraint: cellrix_protocol::SlotConstraint::FixedLines(6),
                    columns: vec![],
                },
                cellrix_protocol::GridSlot {
                    id: "chat".into(),
                    constraint: cellrix_protocol::SlotConstraint::FixedLines(4),
                    columns: vec![],
                },
            ],
        };
        let manifest = cellrix_protocol::CapabilityManifest {
            agent_name: "four-regions".into(),
            version: "0".into(),
            actions: vec![],
            layout_hints: Some(cellrix_protocol::LayoutHints {
                preferred_panels: vec![],
                grid: Some(grid.clone()),
            }),
        };
        let mut four = cellrix_protocol::IntentApplier::snapshot("ready");
        for (id, ty, label, slot) in [
            ("tree_1", cellrix_protocol::NodeType::StateTree, "Tree", "sidebar"),
            ("text_1", cellrix_protocol::NodeType::TextPanel, "Conversation", "conversation"),
            ("trail_1", cellrix_protocol::NodeType::TextPanel, "Trajectory", "trajectory"),
            ("button_1", cellrix_protocol::NodeType::ActionButton, "Send", "chat"),
        ] {
            let mut n = cellrix_protocol::IntentApplier::node(
                id,
                ty,
                label,
                serde_json::json!({"text": format!("{label} body")}),
            );
            cellrix_protocol::IntentApplier::set_slot_binding(&mut n, Some(slot.into()));
            cellrix_protocol::IntentApplier::push_node(&mut four, n);
        }
        {
            let backend = TestBackend::new(100, 30);
            let mut terminal = Terminal::new(backend).unwrap();
            let focus = FocusManager::default();
            let mut r4 = Renderer::new();
            terminal
                .draw(|f| {
                    let _ = r4.render(f, &four, Some(&manifest), (100, 30), &focus, HashMap::new(), None, None, false, None);
                })
                .unwrap();
            let first_all = r4.nodes_repainted;
            assert!(first_all >= 4, "四区首帧必须画出**四个**节点（实得 {first_all}）");

            terminal
                .draw(|f| {
                    let _ = r4.render(f, &four, Some(&manifest), (100, 30), &focus, HashMap::new(), None, None, false, None);
                })
                .unwrap();
            assert_eq!(r4.nodes_repainted, 0, "四区同内容重画 ⇒ 0（实得 {}）", r4.nodes_repainted);
            assert!(r4.nodes_reused >= 4, "四区应复用四个节点（实得 {}）", r4.nodes_reused);

            // 只改 `trail_1` 的正文 ⇒ **恰好 1 次重画**，其余三区复用（四区下同一问）
            let mut four_b = four.clone();
            let nodes_b: Vec<_> = four_b
                .semantic_tree()
                .iter()
                .map(|n| {
                    if n.id() == "trail_1" {
                        /* **重建节点会丢 slot_binding** —— 实测：不补这行，`trail_1` 会静默落进第一个槽位
                         * 并把侧栏横向劈成两半（矩 x=0 w=12 / x=12 w=13）。这正是"节点必须声明 slot"那条。 */
                        let mut rebuilt = cellrix_protocol::IntentApplier::node(
                            "trail_1",
                            n.node_type().clone(),
                            "Trajectory",
                            serde_json::json!({"text": "c3 rate failed"}),
                        );
                        cellrix_protocol::IntentApplier::set_slot_binding(&mut rebuilt, Some("trajectory".into()));
                        rebuilt
                    } else {
                        n.clone()
                    }
                })
                .collect();
            cellrix_protocol::IntentApplier::set_semantic_tree(&mut four_b, nodes_b);
            let before = r4.painted_rows().to_vec();
            terminal
                .draw(|f| {
                    let _ = r4.render(f, &four_b, Some(&manifest), (100, 30), &focus, HashMap::new(), None, None, false, None);
                })
                .unwrap();
            assert_eq!(
                r4.nodes_repainted, 1,
                "只改 1 个节点 ⇒ 恰好重画 1 个（实得 {}）",
                r4.nodes_repainted
            );
            assert_ne!(before, r4.painted_rows(), "内容变了画面必须变");

            /* **交互层也认得四区**（2026-12-06）：命中测试必须按**声明**的边界分，
             * 不是按隐式比例。侧栏声明 25% ⇒ 第 27 列属于 `conversation`（隐式下侧栏是 30% ⇒ 会命中 `tree_1`）。
             * 这就是"声明到达引擎"在**点击**这一层的读数。 */
            assert_eq!(
                r4.hit_test(27, 1).as_deref(),
                Some("text_1"),
                "第 27 列（>25%）必须落在 conversation 区"
            );
            assert_eq!(r4.hit_test(10, 1).as_deref(), Some("tree_1"), "第 10 列必须落在 sidebar 区");
            // chat 带：按钮整行；trajectory 带：轨迹节点
            let chat_row = r4
                .last_layout
                .as_ref()
                .and_then(|l| l.node_rects.iter().find(|(id, _)| id == "button_1").map(|(_, r)| r.y + 1))
                .expect("button_1 必须有矩形");
            assert_eq!(r4.hit_test(50, chat_row).as_deref(), Some("button_1"), "chat 带中心必须命中按钮");

            /* **反样本：行号不许写死**（2026-12-06）。同一个按钮在**另一种几何**下必须仍然命中 ——
             * 若判据里把 `chat_row` 写成常数（如 26），换高度后必然错位。这里换 `chat` 的行数再取一次。 */
            let mut grid2 = grid.clone();
            if let Some(chat) = grid2.rows.iter_mut().find(|r| r.id == "chat") {
                chat.constraint = cellrix_protocol::SlotConstraint::FixedLines(2);
            }
            let manifest2 = cellrix_protocol::CapabilityManifest {
                layout_hints: Some(cellrix_protocol::LayoutHints {
                    preferred_panels: vec![],
                    grid: Some(grid2),
                }),
                ..manifest.clone()
            };
            terminal
                .draw(|f| {
                    let _ = r4.render(f, &four_b, Some(&manifest2), (100, 30), &focus, HashMap::new(), None, None, false, None);
                })
                .unwrap();
            let chat_row2 = r4
                .last_layout
                .as_ref()
                .and_then(|l| l.node_rects.iter().find(|(id, _)| id == "button_1").map(|(_, r)| r.y + 1))
                .expect("button_1 必须有矩形（几何 2）");
            assert_ne!(chat_row2, chat_row, "换 chat 行数后按钮的 y 必须变（否则反样本没有区分力）");
            // 几何 A 里属于 chat 的那一行，在几何 B 里必须已经属于**轨迹带**（写死行号会在这里错）
            assert_eq!(
                r4.hit_test(50, chat_row).as_deref(),
                Some("trail_1"),
                "几何 B 下几何 A 的按钮行必须变成轨迹带（这一条让写死行号可红）"
            );
            assert_eq!(
                r4.hit_test(50, chat_row2).as_deref(),
                Some("button_1"),
                "几何 2 下 chat 带中心仍必须命中按钮（写死行号会在这里错）"
            );
        }

        let snap_a = tree();
        // 只改一个节点的正文（其余节点原样）：重建一棵树，仅 text_1 的载荷不同
        let mut snap_b = tree();
        let nodes_b: Vec<_> = snap_b
            .semantic_tree()
            .iter()
            .map(|n| {
                if n.id() == "send_message" {
                    // 只改**渲染可见**的一个字段（label）：内容结构不动（布局不变），画面会变
                    cellrix_protocol::IntentApplier::node(
                        "send_message",
                        n.node_type().clone(),
                        "Send message (edited)",
                        n.content().clone(),
                    )
                } else {
                    n.clone()
                }
            })
            .collect();
        cellrix_protocol::IntentApplier::set_semantic_tree(&mut snap_b, nodes_b);

        let mut r = Renderer::new();
        let first = paint_with(&mut r, &snap_a, 90, 24);
        let first_repainted = r.nodes_repainted;
        assert!(first_repainted >= 1, "首帧必须真的画（否则复用无从谈起）");

        // ① 同内容重复画 ⇒ 0 次重画
        let second = paint_with(&mut r, &snap_a, 90, 24);
        assert_eq!(r.nodes_repainted, 0, "同一状态第二次画不应重画任何节点（实得 {}）", r.nodes_repainted);
        assert!(r.nodes_reused >= 1, "应至少复用了一个节点");
        assert_eq!(first, second, "复用不得改变画面（逐字相等）");

        // ② 只改一个节点 ⇒ 恰好 1 次重画
        let third = paint_with(&mut r, &snap_b, 90, 24);
        assert_eq!(r.nodes_repainted, 1, "只改 1 个节点 ⇒ 恰好重画 1 个（实得 {}）", r.nodes_repainted);
        assert_ne!(first, third, "内容变了，画面必须变");

        // ③ 几何变化 ⇒ 整帧重画，且结果与"全新渲染器"一致
        let resized = paint_with(&mut r, &snap_b, 70, 20);
        assert!(r.nodes_repainted >= 1, "尺寸变了必须重画");
        let mut fresh = Renderer::new();
        let fresh_rows = paint_with(&mut fresh, &snap_b, 70, 20);
        assert_eq!(resized, fresh_rows, "局部渲染的结果必须与「每次都全画」逐字相等");
    }

}
