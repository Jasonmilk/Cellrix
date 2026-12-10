//! **思考流不进对话**（2026-12-10 · 六流盘点步骤 1）。
//!
//! 上游的思考增量是**推理计划 JSON**；直接当正文会让人以为答非所问（已实测过）。
//! 所以步骤 1 只做**管道 + 计数**：块进 `thinking_chunks`，对话记录一个字都不进。

use cellrix_ui::app::thinking_goes_to_counter_not_chat;

#[test]
fn thinking_chunks_are_counted_and_kept_out_of_history() {
    assert!(thinking_goes_to_counter_not_chat("thinking"), "`thinking` 通道 ⇒ 只计数");
    assert!(
        !thinking_goes_to_counter_not_chat("m1"),
        "普通 message_id ⇒ 仍进对话（答案/草稿路径不变）"
    );
}
