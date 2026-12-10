//! **块列表**（2026-12-10）：一个面板的内容可以是**一串块**，而不是一整段文本。
//!
//! 形状（与 `TagStrip` 同族：一段数据、两种表达）：
//! `content.blocks = [{"kind":"text","text":"…"}, …]`
//!
//! 为什么要它：流式对话里文本是**逐段增长**的；整段替换会让"改了一行"与"全部重来"
//! 在读数上相同。有了块，就能回答"这次只多了第几块"——**增量因此可判**。

use serde_json::Value;

/// 从节点内容里取块（纯函数）。没有 `blocks` ⇒ `None`（**不猜**，交回原来的文本渲染）。
pub fn blocks_of(content: &Value) -> Option<Vec<String>> {
    let arr = content.get("blocks")?.as_array()?;
    Some(
        arr.iter()
            .map(|b| match b {
                Value::String(s) => s.clone(),
                Value::Object(o) => o
                    .get("text")
                    .and_then(|t| t.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| b.to_string()),
                other => other.to_string(),
            })
            .collect(),
    )
}

/// **该从第几块开始画**（纯函数，增量的判据函数）：
/// 返回 `prev` 与 `curr` 的**公共前缀长度**——前面那些块没变，可以整块复用。
/// 判据两向：追加一块 ⇒ 返回旧长度；改第一块 ⇒ 返回 0（不能只画尾巴）。
pub fn first_changed_block(prev: &[String], curr: &[String]) -> usize {
    prev.iter().zip(curr.iter()).take_while(|(a, b)| a == b).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_read_only_when_declared() {
        let with = serde_json::json!({ "blocks": [{"kind":"text","text":"A"}, "B"] });
        assert_eq!(blocks_of(&with).unwrap(), vec!["A".to_string(), "B".to_string()]);
        assert!(blocks_of(&serde_json::json!({ "text": "plain" })).is_none(), "没声明 ⇒ 不猜");
    }

    #[test]
    fn the_paint_start_is_the_common_prefix() {
        let a = vec!["A".to_string(), "B".to_string()];
        let b = vec!["A".to_string(), "B".to_string(), "C".to_string()];
        assert_eq!(first_changed_block(&a, &b), 2, "追加一块 ⇒ 前两块可复用");

        let c = vec!["Z".to_string(), "B".to_string()];
        assert_eq!(first_changed_block(&a, &c), 0, "第一块变了 ⇒ 不能只画尾巴");
    }
}
