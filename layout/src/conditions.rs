//! **节点的出现条件**（2026-12-09）：一个节点可以声明"满足 X 才出现"。
//!
//! 为什么写在 `content` 里而不是加一个线上字段：线协议（`NodeWire`/`SemanticNode`）一动就是
//! 版本矩阵 + 双侧一致性 + agui 契约的连锁变更；而 `content` 本来就是自由数据。
//! 所以这一步按**约定**做（具名、可判、可回退），等它被证明需要类型化再升格为字段。
//!
//! 形状：`{"when": {"field": "skipped", "op": ">", "value": 0}}`
//! 语义：`content.when` 缺失 ⇒ **永远显示**（缺省不改变任何现有行为）。
//! 求值对象是**快照自己的 metrics**（不是外部状态）：条件因此可复现、可判。

use cellrix_protocol::SemanticNode;

/// 条件是否成立。缺省（没有 `when`）恒为 `true`。
pub fn holds(node: &SemanticNode, metrics: &serde_json::Value) -> bool {
    let Some(w) = node.content().get("when") else { return true };
    let Some(field) = w.get("field").and_then(|v| v.as_str()) else { return true };
    let op = w.get("op").and_then(|v| v.as_str()).unwrap_or(">");
    let actual = metrics.get(field).and_then(|v| v.as_f64());
    let want = w.get("value").and_then(|v| v.as_f64()).unwrap_or(0.0);
    // 字段不存在 ⇒ **不成立**（宁可少画一个，也不要凭缺失当作"成立"）。
    let Some(a) = actual else { return false };
    match op {
        ">" => a > want,
        ">=" => a >= want,
        "<" => a < want,
        "<=" => a <= want,
        "==" => a == want,
        "!=" => a != want,
        _ => true, // 未知算子：不因拼错而隐藏内容（保守方向与"字段缺失"相反，具名如下）
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(when: Option<serde_json::Value>) -> SemanticNode {
        let content = match when {
            Some(w) => serde_json::json!({ "text": "x", "when": w }),
            None => serde_json::json!({ "text": "x" }),
        };
        cellrix_protocol::IntentApplier::node("n", cellrix_protocol::NodeType::TextPanel, "N", content)
    }

    /// 判据两向：**没有 when ⇒ 显示**；**声明了条件 ⇒ 只在成立时显示**（含字段缺失）。
    #[test]
    fn a_condition_hides_a_node_only_when_it_is_declared_and_false() {
        let m = serde_json::json!({ "skipped": 0, "count": 5 });
        assert!(holds(&node(None), &m), "没声明条件 ⇒ 永远显示（不改变现有行为）");

        let skip = node(Some(serde_json::json!({ "field": "skipped", "op": ">", "value": 0 })));
        assert!(!holds(&skip, &m), "skipped=0 ⇒ 条件不成立 ⇒ 不显示");
        assert!(holds(&skip, &serde_json::json!({ "skipped": 2 })), "skipped=2 ⇒ 显示");

        let missing = node(Some(serde_json::json!({ "field": "nope", "op": ">", "value": 0 })));
        assert!(!holds(&missing, &m), "字段缺失 ⇒ 不成立（缺失不得被当作成立）");
    }

    /* ── 下面这组把 `holds` 的**保守方向**逐条钉住（2026-12-11）。
     *
     * 为什么需要：条件求值有**两个相反方向**的兜底，都写在注释里、都没有用例：
     * · 算子拼错 ⇒ **显示**（"不因拼错而隐藏内容"）；
     * · 字段缺失/非数值 ⇒ **隐藏**（"宁可少画一个"）。
     * 两条都是"声明写歪了"的情况，方向却相反 ⇒ 必须各自有用例，否则哪天被"统一"掉没人知道。
     * 另外两条是**可疑口径**（未裁），这里只钉住现状，防止静默漂移：
     * · `value` 写成字符串（`"3"`）⇒ `as_f64()` 取不到 ⇒ 当作 **0**（不是报错，也不是"不成立"）；
     * · `when` 本身不是对象 ⇒ 当作"没声明" ⇒ **显示**。
     */

    #[test]
    fn a_misspelled_operator_shows_the_node_instead_of_hiding_it() {
        let n = node(Some(serde_json::json!({ "field": "count", "op": "===", "value": 1 })));
        assert!(
            holds(&n, &serde_json::json!({ "count": 5 })),
            "算子拼错 ⇒ 显示（写错不该让人看不见内容）"
        );
    }

    #[test]
    fn a_non_numeric_metric_hides_the_node() {
        let n = node(Some(serde_json::json!({ "field": "degraded", "op": ">", "value": 0 })));
        assert!(
            !holds(&n, &serde_json::json!({ "degraded": "yes" })),
            "metric 不是数值 ⇒ 不成立（与算子拼错的方向**相反**，两条都保留）"
        );
        assert!(
            !holds(&n, &serde_json::json!({ "degraded": null })),
            "metric 为 null ⇒ 不成立"
        );
    }

    #[test]
    fn every_named_operator_means_what_it_says() {
        let m = serde_json::json!({ "v": 3 });
        let cases = [
            (">", 2.0, true), (">", 3.0, false),
            (">=", 3.0, true), (">=", 4.0, false),
            ("<", 4.0, true), ("<", 3.0, false),
            ("<=", 3.0, true), ("<=", 2.0, false),
            ("==", 3.0, true), ("==", 2.0, false),
            ("!=", 2.0, true), ("!=", 3.0, false),
        ];
        for (op, value, want) in cases {
            let n = node(Some(serde_json::json!({ "field": "v", "op": op, "value": value })));
            assert_eq!(holds(&n, &m), want, "算子 {op} · value={value} ⇒ 期望 {want}");
        }
    }

    /// `op` 省略 ⇒ 默认 `>`（不是"恒真"，也不是"报错"）。
    #[test]
    fn a_missing_operator_defaults_to_greater_than() {
        let n = node(Some(serde_json::json!({ "field": "v", "value": 2 })));
        assert!(holds(&n, &serde_json::json!({ "v": 3 })), "缺 op ⇒ 按 > 比");
        assert!(!holds(&n, &serde_json::json!({ "v": 2 })), "缺 op ⇒ 按 > 比（相等不成立）");
    }

    /// **可疑口径（未裁，只钉现状）**：`value` 写成字符串 ⇒ 当作 0。
    #[test]
    fn a_stringly_value_is_currently_read_as_zero() {
        let n = node(Some(serde_json::json!({ "field": "v", "op": ">", "value": "3" })));
        assert!(
            holds(&n, &serde_json::json!({ "v": 1 })),
            "现状：value 是字符串 \"3\" ⇒ 当作 0 ⇒ 1 > 0 成立。若不是这个口径，本用例先红"
        );
        assert!(
            !holds(&n, &serde_json::json!({ "v": 0 })),
            "现状：0 > 0 不成立"
        );
    }

    /// **可疑口径（未裁，只钉现状）**：`when` 不是对象 ⇒ 当作"没声明" ⇒ 显示。
    #[test]
    fn a_when_that_is_not_an_object_is_treated_as_no_condition() {
        for odd in [serde_json::json!(true), serde_json::json!("yes"), serde_json::json!(3)] {
            assert!(
                holds(&node(Some(odd.clone())), &serde_json::json!({})),
                "when={odd} ⇒ 现状是显示（当作没声明）"
            );
        }
        let no_field = node(Some(serde_json::json!({ "op": ">", "value": 0 })));
        assert!(holds(&no_field, &serde_json::json!({})), "when 缺 field ⇒ 现状是显示");
    }
}

/// **输入区必须在阅读区下方**（2026-12-10 · 附录 N.4 第 2 条）。
///
/// 判据是**几何**，不是观感：输入槽位的 `y` 必须大于阅读槽位的底边。
/// 纯函数，便于两向验证（把两块对调 ⇒ 必须返回 false）。
pub fn input_is_below(reading: &(u16, u16, u16, u16), input: &(u16, u16, u16, u16)) -> bool {
    let (_rx, ry, _rw, rh) = *reading;
    let (_ix, iy, _iw, _ih) = *input;
    iy > ry.saturating_add(rh).saturating_sub(1)
}

#[cfg(test)]
mod order_tests {
    use super::*;

    /// 两向：正常顺序 ⇒ true；对调 ⇒ false。
    #[test]
    fn the_input_region_sits_below_the_reading_region() {
        let reading = (0u16, 0u16, 100u16, 24u16); // 顶到第 24 行
        let input = (0u16, 24u16, 100u16, 3u16); // 紧接其下
        assert!(input_is_below(&reading, &input), "输入在阅读区下方 ⇒ true");

        assert!(!input_is_below(&input, &reading), "对调后必须 false（否则判据恒真）");
    }
}
