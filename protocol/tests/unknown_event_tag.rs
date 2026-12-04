//! **未知事件类型必须是"具名错误"，不许静默忽略**（S1 判据 ①）。
//!
//! 背景（`docs/PLAN-interactive-surface.md` §3 S1）：`AgentEvent` 只有 4 个变体，用
//! `#[serde(tag = "event", content = "data")]` 编码。将来要加 AG-UI 类事件（`run_started`/`step_*`…），
//! 老客户端收到不认识的 `event` 时**必须明确报错**，否则"扩变体"就是破坏性改动而且看不见。
//!
//! 本测试只钉协议层：未知 tag ⇒ Err，且错误串里能看出**是什么 tag 不认识**。
//! 流是否终止、两条 channel 是否都收到 Err 属传输层，见 `transport/tests/unknown_event_stops_the_stream.rs`。

use cellrix_protocol::AgentEvent;

#[test]
fn an_unknown_event_tag_is_a_named_error_not_a_silent_skip() {
    // JSON 线格式：未知变体名
    let raw = r#"{"event":"run_started","data":{}}"#;
    let err = serde_json::from_str::<AgentEvent>(raw).expect_err("未知事件类型必须被拒绝");
    let msg = err.to_string();
    assert!(
        msg.contains("run_started") || msg.contains("unknown variant"),
        "错误必须能指认不认识的 tag（否则排障时只剩一句「解析失败」）：{msg}"
    );

    // 反样本：已知变体必须仍然正常解析（否则「拒绝」可能是常量）
    let ok = serde_json::from_str::<AgentEvent>(r#"{"event":"heartbeat","data":{"epoch":7}}"#)
        .expect("已知变体必须解析成功");
    assert!(matches!(ok, AgentEvent::Heartbeat { epoch: 7 }));
}
