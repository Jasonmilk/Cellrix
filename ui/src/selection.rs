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
}

impl SelectionManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start_drag(&mut self, x: u16, y: u16) {
        self.start = Some((x, y));
        self.end = None;
        self.dragging = true;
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
    }

    pub fn is_active(&self) -> bool {
        self.start.is_some() && self.end.is_some()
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
