//! **一条助手消息的内部结构**（2026-12-11 · 对齐 DSH `assistant.ts` 的块模型）。
//!
//! 为什么需要它：现在"正文""思考""工具"是三块独立区域各自更新，
//! 于是**它们的先后顺序无法表达**，折叠也只能按面板折而不能按轮折。
//! 块模型把"这条消息经历了什么"变成一个**有序列表**，渲染只是把它画出来。
//!
//! 约束（可判）：
//!  - **只追加**（append-only）：已有块的内容可增长，但**不重排**；
//!  - 顺序 = 真实发生顺序（思考块可以在正文之前/之间）；
//!  - `text()` 由块推导（**事实单源**：不再另存一份"整段正文"）。

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// 助手可见正文（逐字增长）。
    Text(String),
    /// 推理/思考（只在展开时完整可见）。
    Reasoning(String),
    /// 一次工具调用及其结果。
    Tool { name: String, ok: bool, ms: u64 },
    /// 来自 verifier 工具的 L2 derivation chain；不是模型正文，默认折叠。
    Proof(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Blocks(Vec<Block>);

impl Blocks {
    /// 正文增量并入**最后一个 Text 块**（同上理由：流式与思考交替到达）。
    /// 为什么是"最后一个"而不是"第一个"：正文是连续的答案，思考最多一段且已归并到最前
    /// ⇒ 这样稳定得到 `[Reasoning?, Text]` 两块，而不是被切成一串。
    pub fn push_text(&mut self, delta: &str) {
        for b in self.0.iter_mut().rev() {
            if let Block::Text(t) = b {
                t.push_str(delta);
                return;
            }
        }
        self.0.push(Block::Text(delta.to_string()));
    }

    /// 思考增量**并进同一个 Reasoning 块**（2026-12-11 实测修正）：
    /// 上游的 `think` 与正文 `delta` 会在不同帧里**交替到达**，若按"相邻同类才合并"，
    /// 一次回答会被切成十几段 Think 行（真机读数：`Think 我是 Ag` / `Think nes-3.0-flash，由`…）。
    /// 思考在语义上是**一段**（这条回答的推理），因此合并到**第一个** Reasoning 块。
    /// **具名局限**：若模型真在中途多次思考，这里会把它们并成一段（顺序信息丢失）。
    pub fn push_reasoning(&mut self, delta: &str) {
        for b in self.0.iter_mut() {
            if let Block::Reasoning(t) = b {
                t.push_str(delta);
                return;
            }
        }
        self.0.push(Block::Reasoning(delta.to_string()));
    }

    pub fn push_tool(&mut self, name: &str, ok: bool, ms: u64) {
        self.0.push(Block::Tool { name: name.to_string(), ok, ms });
    }

    pub fn push_proof(&mut self, text: &str) {
        let t = text.trim();
        if !t.is_empty() { self.0.push(Block::Proof(t.to_string())); }
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Block> { self.0.iter() }
    pub fn len(&self) -> usize { self.0.len() }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }

    /// **这条记录说了没有**（2026-12-11 · F5 余项）：正文/思考/工具**任一**非空即为有内容。
    ///
    /// 为什么不能直接用 `is_empty()`：`ChatEntry::new(_, _, "")` 会留下一个**空 Text 块**
    /// ⇒ `is_empty()` 为假，而这条记录其实一个字都没说。
    /// 用它判"空"，空记录就会被当成"流已产出"（`failure_status` 的假阳性正是这一处）。
    pub fn has_content(&self) -> bool {
        self.0.iter().any(|b| match b {
            Block::Text(t) => !t.is_empty(),
            Block::Reasoning(t) => !t.is_empty(),
            Block::Tool { .. } => true,
            Block::Proof(t) => !t.is_empty(),
        })
    }

    /// 可见正文 = 所有 `Text` 块按顺序拼接（**唯一来源**）。
    pub fn text(&self) -> String {
        let mut out = String::new();
        for b in &self.0 {
            if let Block::Text(t) = b { out.push_str(t); }
        }
        out
    }

    /// 折叠态摘要：取**最后一个 Reasoning 块的最新非空行**（DSH 语义）。
    pub fn reasoning_tail(&self) -> &str {
        for b in self.0.iter().rev() {
            if let Block::Reasoning(t) = b {
                return t.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
            }
        }
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 判据一：**同类相邻合并、异类保留顺序**（思考在正文之前 ⇒ 顺序必须反映出来）。
    #[test]
    fn blocks_keep_the_order_things_happened_in() {
        let mut b = Blocks::default();
        b.push_reasoning("先想");
        b.push_reasoning("再想");
        b.push_text("答");
        b.push_text("案");
        assert_eq!(b.len(), 2, "相邻同类合并 ⇒ 两块");
        let kinds: Vec<&str> = b.iter().map(|x| match x {
            Block::Text(_) => "text", Block::Reasoning(_) => "reasoning", Block::Tool { .. } => "tool", Block::Proof(_) => "proof",
        }).collect();
        assert_eq!(kinds, vec!["reasoning", "text"], "顺序必须与发生顺序一致");
        assert_eq!(b.text(), "答案");
    }

    /// 判据三：**交替到达的思考并成一段**（真机实测的形态）。
    #[test]
    fn alternating_reasoning_still_forms_one_block() {
        let mut b = Blocks::default();
        b.push_reasoning("我是 Ag");
        b.push_text("答案");
        b.push_reasoning("nes-3.0");
        assert_eq!(b.len(), 2, "思考并成一块，正文一块");
        let kinds: Vec<&str> = b.iter().map(|x| match x {
            Block::Text(_) => "text", Block::Reasoning(_) => "reasoning", Block::Tool { .. } => "tool", Block::Proof(_) => "proof",
        }).collect();
        assert_eq!(kinds, vec!["reasoning", "text"], "思考仍在正文之前");
    }

    #[test]
    fn proof_blocks_are_not_model_text_and_survive_as_their_own_entry() {
        let mut b = Blocks::default();
        b.push_text("答案");
        b.push_proof("1. c1 × -1\n⇒ target");
        let kinds: Vec<&str> = b.iter().map(|x| match x {
            Block::Text(_) => "text", Block::Reasoning(_) => "reasoning", Block::Tool { .. } => "tool", Block::Proof(_) => "proof",
        }).collect();
        assert_eq!(kinds, vec!["text", "proof"]);
        assert_eq!(b.text(), "答案", "proof 不是模型正文");
        assert!(b.has_content());
    }

    /// 判据二：**折叠摘要取最后一个思考块的末行**（不是首行、不是全文）。
    #[test]
    fn the_folded_summary_comes_from_the_last_reasoning_line() {
        let mut b = Blocks::default();
        b.push_reasoning("第一行\n最后一行");
        assert_eq!(b.reasoning_tail(), "最后一行");
        b.push_text("答");
        assert_eq!(b.reasoning_tail(), "最后一行", "正文块不影响思考摘要");
    }
}
