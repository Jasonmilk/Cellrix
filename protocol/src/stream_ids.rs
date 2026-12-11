//! **流标识**（2026-12-11）：`TextMessageContent.message_id` 的取值域。
//!
//! 放在协议层，是因为**两侧都要用**（桥发、视图收）——散在两边迟早对不上。
//! **具名局限**：`system` 借用正文通道，语义上是它的**子类型**（不是模型输出）；
//! 将来应迁移为独立系统事件类型，届时本模块整体退役。

/// 推理流（模型的思考过程）。
pub const MSG_THINKING: &str = "thinking";
/// 答案流（模型正文）。
pub const MSG_STREAM: &str = "stream";
/// 系统提示（本进程要说的话，**不是**模型输出）。
pub const MSG_SYSTEM: &str = "system";

#[cfg(test)]
mod tests {
    use super::*;
    /// 判据：三个标识互不相同（撞名会让"谁在说话"失效）。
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
