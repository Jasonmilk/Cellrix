// ui/src/selection.rs
//! Physical selection capture: mouse drag over semantic boundaries.

use ratatui::layout::Rect;
use cellrix_layout::{LayoutRect, MouseSelector};
use cellrix_protocol::SemanticSnapshot;

#[derive(Debug, Clone, Default)]
pub struct SelectionManager {
    start: Option<(u16, u16)>,
    end: Option<(u16, u16)>,
    dragging: bool,
    /// 这一次拖动的**选择域**（2026-12-04）：`true` = 框/容器域。
    /// 在**按下那一刻**记下，不在释放时再看修饰键 —— 否则人手松 `Alt` 快了一点，
    /// 同一次拖动就会从「框选」悄悄变成「逐行选择」。它描述的是这次拖动本身，不是模式。
    frame_domain: bool,
}

impl SelectionManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start_drag(&mut self, x: u16, y: u16) {
        self.start = Some((x, y));
        self.end = None;
        self.dragging = true;
        self.frame_domain = false;
    }

    /// 带选择域的按下：`frame = true` ⇒ 这一次拖动按「框/容器」取内容。
    pub fn start_drag_in(&mut self, x: u16, y: u16, frame: bool) {
        self.start_drag(x, y);
        self.frame_domain = frame;
    }

    /// 本次拖动的选择域是否按「框/容器」算。
    pub fn is_frame_domain(&self) -> bool {
        self.frame_domain
    }

    pub fn update_drag(&mut self, x: u16, y: u16) {
        if self.dragging {
            self.end = Some((x, y));
        }
    }

    pub fn end_drag(&mut self) -> Option<Rect> {
        if let (Some((x1, y1)), Some((x2, y2))) = (self.start, self.end) {
            self.dragging = false; 
            let x = x1.min(x2);
            let y = y1.min(y2);
            let width = (x1 as i32 - x2 as i32).abs() as u16 + 1;
            let height = (y1 as i32 - y2 as i32).abs() as u16 + 1;
            Some(Rect::new(x, y, width, height))
        } else {
            None
        }
    }

    pub fn clear(&mut self) {
        self.start = None;
        self.end = None;
        self.dragging = false;
        self.frame_domain = false;
    }

    pub fn is_active(&self) -> bool {
        self.start.is_some() && self.end.is_some()
    }


    /// **所选即所得**：把拖出来的矩形按**屏幕上已画出的字符**抄下来。
    ///
    /// 与 `extract_text` 的区别：后者从源文本按自己的换行算法重排再切，组件内边距/换行宽度稍有不同，
    /// 复制出来的字就和屏幕上看到的不一样。这里直接取那一帧的字符行，所见即所得。
    pub fn extract_painted(&self, rect: Rect, painted: &[String], painted_x: &[Vec<u16>]) -> String {
        let mut out: Vec<String> = Vec::new();
        let x0 = rect.x;
        let x1 = rect.x.saturating_add(rect.width);
        let y_end = (rect.y as usize).saturating_add(rect.height as usize);
        for y in rect.y as usize..y_end.min(painted.len()) {
            let chars: Vec<char> = painted[y].chars().collect();
            let xs: &[u16] = painted_x.get(y).map(|v| v.as_slice()).unwrap_or(&[]);
            let mut line = String::new();
            for (i, ch) in chars.iter().enumerate() {
                // 该字符落在哪一列；宽字符占两格，但起点才是判据
                let at = *xs.get(i).unwrap_or(&u16::MAX);
                if at >= x0 && at < x1 {
                    line.push(*ch);
                }
            }
            out.push(line.trim_end().to_string());
        }
        while out.last().map(|l| l.is_empty()).unwrap_or(false) {
            out.pop();
        }
        out.join("\n")
    }

    /// 核心修复一：增加正在拖动（已启动）的物理判定，保障首包 Drag 穿透
    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    pub fn get_range(&self) -> Option<((u16, u16), (u16, u16))> {
        if let (Some(s), Some(e)) = (self.start, self.end) {
            Some((s, e))
        } else {
            None
        }
    }

    pub fn extract_text(
        &self,
        rect: Rect,
        node_rects: &[(String, LayoutRect)],
        snapshot: &SemanticSnapshot,
    ) -> String {
        // 核心修复二：执行 rect.width - 1 与 height - 1 的闭区间映射，彻底消除 discrete 差一导致的多行拦截 Bug！
        MouseSelector::select_text(
            rect.x,
            rect.y,
            rect.x + rect.width - 1,
            rect.y + rect.height - 1,
            node_rects,
            snapshot.semantic_tree(),
        )
        .unwrap_or_default()
    }

    /// 件寅·格 C：**框/容器选择域**的默认入口（opt-in）。
    /// 只包一层唯一 `MouseSelector::select_box`，不新增第二个框选纯函数；
    /// 返回 `(框 id, 框内文本)`，结果只作视图输出，不写事件流、不落盘。
    /// `extract_text` 逐字未动 ⇒ Normal 模式的逐行/字符选择一条不退化。
    pub fn extract_box(
        &self,
        at_x: u16,
        at_y: u16,
        node_rects: &[(String, LayoutRect)],
        snapshot: &SemanticSnapshot,
    ) -> Option<(String, String)> {
        self.extract_box_preferring(at_x, at_y, node_rects, snapshot, None)
    }

    /// 带**优先框**的框选（2026-12-04 件卯·M5.4）。
    ///
    /// 鼠标拖拽要「最内层」；但 `F3` 是按**焦点节点的 id** 选框 —— 若内外两框共用左上角，
    /// 光凭一个点会选到更小的那个，**不是人聚焦的那个**。所以这里给一个优先 id：
    /// 点落在它的矩形内就选它，否则退回「最内层」。
    pub fn extract_box_preferring(
        &self,
        at_x: u16,
        at_y: u16,
        node_rects: &[(String, LayoutRect)],
        snapshot: &SemanticSnapshot,
        prefer: Option<&str>,
    ) -> Option<(String, String)> {
        if let Some(id) = prefer {
            let hit = node_rects.iter().find(|(nid, r)| {
                nid == id
                    && at_x >= r.x
                    && at_x < r.x + r.width
                    && at_y >= r.y
                    && at_y < r.y + r.height
            });
            if let Some((nid, rect)) = hit {
                return MouseSelector::select_box(rect.x, rect.y, &[(nid.clone(), *rect)], snapshot.semantic_tree())
                    .or_else(|| {
                        MouseSelector::select_box(at_x, at_y, node_rects, snapshot.semantic_tree())
                    });
            }
        }
        MouseSelector::select_box(at_x, at_y, node_rects, snapshot.semantic_tree())
    }
}

#[cfg(test)]
mod frame_tests {
    use super::SelectionManager;
    use cellrix_layout::{LayoutRect, MouseSelector};
    use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};
    use ratatui::layout::Rect;

    fn frames() -> (Vec<(String, LayoutRect)>, SemanticSnapshot) {
        let rects = vec![
            ("slot".to_string(), LayoutRect { x: 0, y: 0, width: 40, height: 10 }),
            ("inner".to_string(), LayoutRect { x: 2, y: 2, width: 8, height: 3 }),
            ("right".to_string(), LayoutRect { x: 20, y: 0, width: 10, height: 5 }),
        ];
        let nodes = vec![
            IntentApplier::node("slot", NodeType::TextPanel, "slot", serde_json::json!("outer-content")),
            IntentApplier::node("inner", NodeType::TextPanel, "inner", serde_json::json!("inner-content")),
            IntentApplier::node("right", NodeType::TextPanel, "right", serde_json::json!("right-content")),
        ];
        let mut s = IntentApplier::snapshot("ready");
        for n in nodes { IntentApplier::push_node(&mut s, n); }
        (rects, s)
    }

    /// 判据①：嵌套时取面积最小的内层框，且只取该框自己的内容。
    #[test]
    fn extract_box_hits_the_innermost_frame_only() {
        let (rects, snap) = frames();
        let (id, text) = SelectionManager::new()
            .extract_box(3, 3, &rects, &snap)
            .expect("点 (3,3) 落在两层框内");
        assert_eq!(id, "inner", "嵌套须取最内层，不是首个命中的外层");
        assert!(text.contains("inner-content"), "{text}");
        assert!(!text.contains("outer-content"), "不得把外层卷进来：{text}");
    }

    /// 判据⑤：框 id 可指认 + 不相交框互不串内容。
    #[test]
    fn a_disjoint_frame_never_leaks_its_neighbour() {
        let (rects, snap) = frames();
        let (id, text) = SelectionManager::new()
            .extract_box(22, 2, &rects, &snap)
            .expect("命中 right");
        assert_eq!(id, "right");
        assert!(text.contains("right-content"), "{text}");
        assert!(!text.contains("inner-content"), "{text}");
    }

    /// 增量①：反向拖与正向拖得到**同一个**归一化 rect ⇒ 不会越出命中框。
    #[test]
    fn reverse_drag_yields_the_same_rect_as_forward_drag() {
        let mut a = SelectionManager::new();
        a.start_drag(2, 1); a.update_drag(10, 5);
        let forward = a.end_drag().unwrap();
        let mut b = SelectionManager::new();
        b.start_drag(10, 5); b.update_drag(2, 1);
        let reverse = b.end_drag().unwrap();
        assert_eq!(forward, reverse, "反向拖不得改变选区几何");
        assert_eq!(reverse, Rect::new(2, 1, 9, 5));
    }

    /// 判据③：默认路径仍是 select_text（框选是 opt-in，不替换既有形状）。
    #[test]
    fn the_default_text_path_is_unchanged() {
        let (rects, snap) = frames();
        let sm = SelectionManager::new();
        let r = Rect::new(2, 2, 3, 1);
        let via_manager = sm.extract_text(r, &rects, &snap);
        let direct = MouseSelector::select_text(
            r.x, r.y, r.x + r.width - 1, r.y + r.height - 1, &rects, snap.semantic_tree(),
        ).unwrap_or_default();
        assert_eq!(via_manager, direct, "extract_text 仍逐字委托 select_text");
    }
}

#[cfg(test)]
mod nested_corner_tests {
    /* 件卯·M5.4：**同左上角的嵌套框**。两个框共用 `(x,y)`、内层更小。
     * 这是最容易被"取最内层"规则顶掉焦点的形态。 */
    use super::SelectionManager;
    use cellrix_layout::{LayoutRect, MouseSelector};
    use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};

    fn snap() -> SemanticSnapshot {
        let mut s = IntentApplier::snapshot("ready");
        for id in ["outer", "inner"] {
            IntentApplier::push_node(
                &mut s,
                IntentApplier::node(id, NodeType::TextPanel, id, serde_json::json!({ "text": format!("content-{id}") })),
            );
        }
        s
    }

    fn rects() -> Vec<(String, LayoutRect)> {
        vec![
            ("outer".into(), LayoutRect { x: 0, y: 0, width: 40, height: 10 }),
            ("inner".into(), LayoutRect { x: 0, y: 0, width: 10, height: 4 }),
        ]
    }

    #[test]
    fn mouse_still_takes_the_innermost_frame() {
        // 鼠标拖拽的语义是「点在哪层就选哪层」⇒ 仍取最内层
        let (id, _) = MouseSelector::select_box(1, 1, &rects(), snap().semantic_tree()).expect("hit");
        assert_eq!(id, "inner", "鼠标路径必须仍取最内层");
    }

    #[test]
    fn focus_prefers_the_frame_it_was_told_about() {
        // F3 的语义是「焦点节点所在的框」⇒ 不能被更小的内层框顶掉
        let sel = SelectionManager::new();
        let (id, text) =
            sel.extract_box_preferring(0, 0, &rects(), &snap(), Some("outer")).expect("hit");
        assert_eq!(id, "outer", "焦点框必须按 id 优先，实得 {id}");
        assert!(text.contains("content-outer"), "{text}");
    }

    #[test]
    fn focus_preference_does_not_leak_to_a_frame_the_point_is_not_in() {
        let sel = SelectionManager::new();
        // 点在 (20,8)：只在 outer 里 ⇒ 仍返回 outer（优先项不存在时退回常规规则）
        let (id, _) = sel.extract_box_preferring(20, 8, &rects(), &snap(), Some("inner")).expect("hit");
        assert_eq!(id, "outer", "优先项不含该点 ⇒ 必须退回常规规则");
    }
}

#[cfg(test)]
mod mouse_domain_tests {
    /*! 鼠标选择域由**拖动本身**携带（2026-12-04 P1.1）：Alt 拖动 = 框/容器域，
     * 普通拖动 = 逐行/字符（旧路径）。判据钉在 `Renderer::handle_mouse_event` 的真实分支上。 */
    use crate::Renderer;
    use cellrix_protocol::{IntentApplier, NodeType, SemanticSnapshot};
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

    fn snap() -> SemanticSnapshot {
        let mut s = IntentApplier::snapshot("ready");
        for (id, text) in [("left", "LEFT-CONTENT"), ("right", "RIGHT-CONTENT")] {
            IntentApplier::push_node(
                &mut s,
                IntentApplier::node(id, NodeType::TextPanel, id, serde_json::json!(text)),
            );
        }
        s
    }

    fn drag(mods: KeyModifiers, from: (u16, u16), to: (u16, u16)) -> MouseEvent {
        let _ = from;
        MouseEvent {
            kind: MouseEventKind::Up(MouseButton::Left),
            column: to.0,
            row: to.1,
            modifiers: mods,
        }
    }

    #[test]
    fn alt_drag_selects_only_the_hit_frame() {
        let mut r = Renderer::new();
        // 直接注入几何与快照（`select_frame` 与本用例同一来源）
        r.set_layout_and_snapshot_for_test(
            vec![
                ("left".to_string(), cellrix_layout::LayoutRect { x: 0, y: 0, width: 30, height: 6 }),
                ("right".to_string(), cellrix_layout::LayoutRect { x: 30, y: 0, width: 30, height: 6 }),
            ],
            snap(),
        );
        let down = MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: 31, row: 1, modifiers: KeyModifiers::ALT };
        let _ = r.handle_mouse_event(down);
        let text = r
            .handle_mouse_event(drag(KeyModifiers::ALT, (31, 1), (40, 3)))
            .expect("Alt 拖动必须产出文本");
        assert!(text.starts_with("[frame:right]"), "必须点名命中的框：{text}");
        assert!(text.contains("RIGHT-CONTENT"), "{text}");
        assert!(!text.contains("LEFT-CONTENT"), "不得把同行邻框内容卷进来：{text}");
    }

    #[test]
    fn the_domain_is_taken_at_press_not_at_release() {
        // 按下时按住 Alt、松手前先松开 Alt（真实的人会这样）⇒ 仍必须是框/容器域
        let mut r = Renderer::new();
        r.set_layout_and_snapshot_for_test(
            vec![
                ("left".to_string(), cellrix_layout::LayoutRect { x: 0, y: 0, width: 30, height: 6 }),
                ("right".to_string(), cellrix_layout::LayoutRect { x: 30, y: 0, width: 30, height: 6 }),
            ],
            snap(),
        );
        let down = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 31, row: 1, modifiers: KeyModifiers::ALT,
        };
        let _ = r.handle_mouse_event(down);
        // 释放时**不带** Alt
        let up = MouseEvent {
            kind: MouseEventKind::Up(MouseButton::Left),
            column: 40, row: 3, modifiers: KeyModifiers::NONE,
        };
        let text = r.handle_mouse_event(up).expect("仍必须产出文本");
        assert!(
            text.starts_with("[frame:right]"),
            "选择域应由**按下那一刻**决定，释放时的修饰键不得改变它：{text}"
        );
        assert!(!text.contains("LEFT-CONTENT"), "不得卷进邻框：{text}");
    }
}
