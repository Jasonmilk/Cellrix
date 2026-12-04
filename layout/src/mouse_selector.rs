// layout/src/mouse_selector.rs
use cellrix_protocol::SemanticNode;
use crate::LayoutRect;

pub struct MouseSelector;

impl MouseSelector {
    /// Pure mathematical coordinate projection algorithm.
    /// Fully aligned with 1-pixel border offsets to guarantee precision selection.
    pub fn select_text(
        start_x: u16,
        start_y: u16,
        end_x: u16,
        end_y: u16,
        node_rects: &[(String, LayoutRect)],
        nodes: &[SemanticNode],
    ) -> Option<String> {
        // 1. Normalize dragging directions
        let (s_x, s_y, e_x, e_y) = if start_y < end_y || (start_y == end_y && start_x <= end_x) {
            (start_x, start_y, end_x, end_y)
        } else {
            (end_x, end_y, start_x, start_y)
        };

        // 2. Physical collision detection: locate target node rect
        let mut target_node_id: Option<&str> = None;
        let mut target_rect: Option<LayoutRect> = None;

        for (node_id, rect) in node_rects {
            if s_x >= rect.x
                && s_x < rect.x + rect.width
                && s_y >= rect.y
                && s_y < rect.y + rect.height
            {
                target_node_id = Some(node_id);
                target_rect = Some(*rect);
                break;
            }
        }

        let node_id = target_node_id?;
        let rect = target_rect?;
        
        let node = nodes.iter().find(|n| n.id() == node_id)?;
        
        // Decoupled JSON fallback extraction
        let raw_text_owned = match node.content().get("text").and_then(|v| v.as_str()) {
            Some(s) => s.to_string(),
            None => serde_json::to_string_pretty(&node.content()).unwrap_or_default(),
        };
        let raw_text = &raw_text_owned;

        // 3. Core Fix: Subtract 1-pixel padding offset (due to Block borders ALL)
        // This aligns the mouse coordinates with actual rendered text offsets.
        let rel_s_x = s_x.saturating_sub(rect.x).saturating_sub(1);
        let rel_s_y = s_y.saturating_sub(rect.y).saturating_sub(1);
        
        let rel_e_x = (e_x.saturating_sub(rect.x).saturating_sub(1)).min(rect.width.saturating_sub(2));
        let rel_e_y = (e_y.saturating_sub(rect.y).saturating_sub(1)).min(rect.height.saturating_sub(2));

        // 4. Wrap text dynamically using the clean text area width (width - 2)
        let wrap_width = rect.width.saturating_sub(2);
        let wrapped_lines = Self::wrap_text(raw_text, wrap_width);
        if wrapped_lines.is_empty() {
            return None;
        }

        let mut selected_text = Vec::new();

        for y in rel_s_y..=rel_e_y {
            let line_idx = y as usize;
            if line_idx >= wrapped_lines.len() {
                break;
            }
            let line = &wrapped_lines[line_idx];
            let chars: Vec<char> = line.chars().collect();
            if chars.is_empty() {
                selected_text.push(String::new());
                continue;
            }

            let line_len = chars.len();

            let (start_col, end_col) = if rel_s_y == rel_e_y {
                // Case A: Single line selection range
                let s_col = (rel_s_x as usize).min(line_len);
                let e_col = (rel_e_x as usize).min(line_len);
                (s_col, e_col)
            } else if y == rel_s_y {
                // Case B: First line in multi-line selection
                let s_col = (rel_s_x as usize).min(line_len);
                (s_col, line_len)
            } else if y == rel_e_y {
                // Case C: Last line in multi-line selection
                let e_col = (rel_e_x as usize).min(line_len);
                (0, e_col)
            } else {
                // Case D: Middle lines
                (0, line_len)
            };

            if start_col < end_col {
                let slice: String = chars[start_col..end_col].iter().collect();
                selected_text.push(slice);
            }
        }

        Some(selected_text.join("\n"))
    }

    pub fn wrap_text(text: &str, max_width: u16) -> Vec<String> {
        if max_width == 0 {
            return vec![text.to_string()];
        }
        let mut lines = Vec::new();
        for paragraph in text.lines() {
            let chars: Vec<char> = paragraph.chars().collect();
            if chars.is_empty() {
                lines.push(String::new());
                continue;
            }
            let mut chunk = Vec::new();
            for c in chars {
                chunk.push(c);
                if chunk.len() == max_width as usize {
                    lines.push(chunk.iter().collect());
                    chunk.clear();
                }
            }
            if !chunk.is_empty() {
                lines.push(chunk.iter().collect());
            }
        }
        lines
    }

    /// **框/容器级选择**（2026-12-03 件己续；命名避开已占用的 `lane` 语义）。
    ///
    /// 与 [`select_text`] 的区别是**选择域**不同：那里是「起点节点 + 逐行字符切片」
    /// （物理同行多框会被卷进来），这里是「命中的那个框 + 只取该框自己的内容」。
    /// 纯函数：输入投影几何与节点，输出 `(框 id, 框内文本)`；不认识的行/字符一律不取。
    ///
    /// 这是**选择域参数化**的落点：调用方显式选择用它，默认仍走 [`select_text`]。
    pub fn select_box(
        at_x: u16,
        at_y: u16,
        node_rects: &[(String, LayoutRect)],
        nodes: &[SemanticNode],
    ) -> Option<(String, String)> {
        // 命中策略：所有包含该点的框里取**面积最小**的那个（嵌套时即最内层）。
        // 旧口径 `.find()` 取首个命中，父槽位排在内层之前就会误取外层。
        // 面积用 u32 计算，避免 u16 乘法溢出；相等时 min_by_key 保留首个 ⇒ 非嵌套行为不变。
        let (node_id, _rect) = node_rects
            .iter()
            .filter(|(_, r)| {
                at_x >= r.x && at_x < r.x + r.width && at_y >= r.y && at_y < r.y + r.height
            })
            .min_by_key(|(_, r)| (r.width as u32).saturating_mul(r.height as u32))?;
        let node = nodes.iter().find(|n| n.id() == node_id)?;
        /* 只取该框自己的内容（2026-12-04 裁决·案②）：**不做框宽换行**。
         * 理由：剪贴/回显是「事实的读出」，同一份语义不该随框宽变成不同文本；
         * 视觉截断由渲染层负责，选择层只负责把内容原样交出来。 */
        /* 取「**该框的正文**」，不是「该框的原始载荷」：
         * 协议里文本节点的正文在 `content["text"]`（`TextPanel` 同一个契约），
         * 直接把整个对象 `to_string()` 交给剪贴板，人拿到的是 `{"text":"# Hello…"}` 这种**包装泄漏**
         * （2026-12-04 真 pty 读数：F3 后状态栏就是 `[frame:text_1] {"text":"# He…`）。
         * 有 `text` 就交正文；没有才退回原始载荷 —— 结构不同但不藏。 */
        let text = match node.content() {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Object(map) => match map.get("text").and_then(|v| v.as_str()) {
                Some(body) => body.to_string(),
                None => node.content().to_string(),
            },
            other => other.to_string(),
        };
        Some((node_id.clone(), text))
    }
}

#[cfg(test)]
mod innermost_tests {
    use super::MouseSelector;
    use crate::LayoutRect;
    use cellrix_protocol::{IntentApplier, NodeType};

    /// 同一 slot 内一个大框含一个小框：点在内层 ⇒ 必须返回内层，且只取内层内容。
    #[test]
    fn the_innermost_frame_wins_when_rects_overlap() {
        let rects = vec![
            ("slot".to_string(), LayoutRect { x: 0, y: 0, width: 40, height: 10 }),
            ("inner".to_string(), LayoutRect { x: 2, y: 2, width: 8, height: 3 }),
        ];
        let nodes = vec![
            IntentApplier::node(
                "slot", NodeType::TextPanel, "slot",
                serde_json::json!("outer-content"),
            ),
            IntentApplier::node(
                "inner", NodeType::TextPanel, "inner",
                serde_json::json!("inner-content"),
            ),
        ];
        let (id, text) = MouseSelector::select_box(3, 3, &rects, &nodes)
            .expect("点 (3,3) 同时落在两框内，必须命中其一");
        assert_eq!(id, "inner", "嵌套时须取面积最小的内层框，不是首个命中的外层");
        assert!(text.contains("inner-content"), "只取内层自己的内容：{text}");
        assert!(!text.contains("outer-content"), "不得把外层内容卷进来：{text}");
    }

    /// 非嵌套（两框不相交）时行为与旧 `.find()` 逐字一致 ⇒ 保护既有形状不退化。
    #[test]
    fn disjoint_frames_keep_the_only_hit() {
        let rects = vec![
            ("left".to_string(), LayoutRect { x: 0, y: 0, width: 10, height: 5 }),
            ("right".to_string(), LayoutRect { x: 20, y: 0, width: 10, height: 5 }),
        ];
        let nodes = vec![
            IntentApplier::node(
                "left", NodeType::TextPanel, "left",
                serde_json::json!("left-content"),
            ),
            IntentApplier::node(
                "right", NodeType::TextPanel, "right",
                serde_json::json!("right-content"),
            ),
        ];
        let (id, text) = MouseSelector::select_box(22, 2, &rects, &nodes)
            .expect("命中 right");
        assert_eq!(id, "right");
        assert!(text.contains("right-content"), "{text}");
        assert!(!text.contains("left-content"), "{text}");
    }
}

#[cfg(test)]
mod no_wrap_tests {
    /*! 裁决·案②：框选产出**与框宽无关**（2026-12-04）。
     * 判据：同一份 JSON 内容，在 width=20 与 width=40 的框里取出的文本**逐字相同**。 */
    use super::MouseSelector;
    use crate::LayoutRect;
    use cellrix_protocol::{IntentApplier, NodeType, SemanticNode};

    fn node(id: &str, content: serde_json::Value) -> SemanticNode {
        IntentApplier::node(id, NodeType::TextPanel, id, content)
    }

    #[test]
    fn the_same_content_out_of_a_narrow_and_a_wide_frame_is_byte_identical() {
        let content = serde_json::json!({"text": "a longer body that exceeds the frame"});
        let narrow = vec![("f".to_string(), LayoutRect { x: 0, y: 0, width: 20, height: 6 })];
        let wide = vec![("f".to_string(), LayoutRect { x: 0, y: 0, width: 40, height: 6 })];
        let nodes = vec![node("f", content)];
        let (_, a) = MouseSelector::select_box(1, 1, &narrow, &nodes).expect("narrow");
        let (_, b) = MouseSelector::select_box(1, 1, &wide, &nodes).expect("wide");
        assert_eq!(a, b, "同一内容不同框宽必须逐字相同（宽度不得改变读出文本）");
        assert!(!a.contains('\n'), "不得由选择层插入换行：{a:?}");
    }
    /// **框选交出来的是正文，不是载荷包装**（2026-12-04 真 pty 读数促成的修正）：
    /// `content["text"]` 有值就交那段字符串；没有 `text` 的节点仍交原始 JSON（不藏）。
    #[test]
    fn a_frame_gives_up_its_body_not_its_payload_wrapper() {
        let rect = LayoutRect { x: 0, y: 0, width: 40, height: 6 };
        let rects = vec![("text_1".to_string(), rect)];

        let with_text = cellrix_protocol::IntentApplier::node(
            "text_1",
            NodeType::TextPanel,
            "Instructions",
            serde_json::json!({"text": "# Hello from mock agent"}),
        );
        let (id, body) = MouseSelector::select_box(0, 0, &rects, &[with_text]).expect("命中");
        assert_eq!(id, "text_1");
        assert_eq!(body, "# Hello from mock agent", "交正文；不得带 {{\"text\":…}} 包装");

        let without_text = cellrix_protocol::IntentApplier::node(
            "text_1",
            NodeType::TextPanel,
            "Instructions",
            serde_json::json!({"blocks": [1, 2]}),
        );
        let (_, raw) = MouseSelector::select_box(0, 0, &rects, &[without_text]).expect("命中");
        assert!(raw.contains("blocks"), "没有 text 的节点交原始载荷（不藏信息）：{raw:?}");
    }

}
