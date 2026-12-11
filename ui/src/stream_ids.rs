//! **流标识常量**（2026-12-11）：`message_id` 是**隐式契约**，散落字面量会在多流时撞名。
//!
//! 现在有三条：`thinking`（推理）、`stream`（答案）、`system`（系统提示）。
//! **具名局限**：`system` 借用 `TextMessageContent` 通道，语义上**是它的子类型**，
//! 不是模型输出；将来应迁移为**独立的系统事件类型**，届时这些常量一起退役。

/// 推理流（模型的思考过程）。
pub const MSG_THINKING: &str = "thinking";
/// 答案流（模型正文）。
pub const MSG_STREAM: &str = "stream";
/// 系统提示（本进程要说的话，**不是**模型输出）。
pub const MSG_SYSTEM: &str = "system";

#[cfg(test)]
mod tests {
    use super::*;
    /// 判据：三个标识**互不相同**（撞名会让"谁在说话"失效）。
    #[test]
    fn the_stream_ids_are_distinct() {
        let all = [MSG_THINKING, MSG_STREAM, MSG_SYSTEM];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b, "流标识撞名：{a} vs {b}");
            }
        }
    }
}
