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
    /* 未知变体名要取**明确未覆盖**的一个：`state_delta` 在 anaphase 的 `UNCOVERED` 名单里，
     * 还没打算映射。教训（2026-12-05 实测）：上一版拿 `run_started` 当"未知"，而 v2 一加变体，
     * 它就变成已知了 ⇒ 判据当场红。**未知样本必须取自"明确不映射"的清单**，不能取自"还没做"的名字。 */
    let raw = r#"{"event":"state_delta","data":{}}"#;
    let err = serde_json::from_str::<AgentEvent>(raw).expect_err("未知事件类型必须被拒绝");
    let msg = err.to_string();
    assert!(
        msg.contains("state_delta") || msg.contains("unknown variant"),
        "错误必须能指认不认识的 tag（否则排障时只剩一句「解析失败」）：{msg}"
    );

    // 反样本：已知变体必须仍然正常解析（否则「拒绝」可能是常量）
    let ok = serde_json::from_str::<AgentEvent>(r#"{"event":"heartbeat","data":{"epoch":7}}"#)
        .expect("已知变体必须解析成功");
    assert!(matches!(ok, AgentEvent::Heartbeat { epoch: 7 }));
}

/// **M-1 ②：流式 delta 累加必须等于同一轮的正文**（`docs/PLAN-interactive-surface.md` §4.8.5 判据 2）。
///
/// 为什么要这条：如果 `TextMessageContent` 被当成"全量覆盖"，前端照样能显示，
/// 但**同一轮的内容会被截成最后一段**——肉眼看不出，判据看得很清楚。
#[test]
fn streamed_deltas_accumulate_to_the_final_body() {
    let ev = |delta: &str| AgentEvent::TextMessageContent {
        message_id: "m1".into(),
        delta: delta.into(),
    };
    let events = vec![
        AgentEvent::RunStarted { thread_id: "t".into(), run_id: "r".into() },
        AgentEvent::TextMessageStart { message_id: "m1".into(), role: "assistant".into() },
        ev("Hello"),
        ev(", "),
        ev("world"),
        AgentEvent::TextMessageEnd { message_id: "m1".into() },
        AgentEvent::RunFinished { thread_id: "t".into(), run_id: "r".into() },
    ];
    assert_eq!(AgentEvent::accumulate_text(&events), "Hello, world");

    // 生命周期两端（M-1 ①）：成对出现才算收尾
    assert_eq!(AgentEvent::lifecycle_bounds(&events), (true, true));
    let missing_end: Vec<_> = events
        .iter()
        .filter(|e| !matches!(e, AgentEvent::RunFinished { .. }))
        .cloned()
        .collect();
    assert_eq!(
        AgentEvent::lifecycle_bounds(&missing_end),
        (true, false),
        "缺 RunFinished ⇒ 未收尾（判据靠这个说真话）"
    );

    // 反样本意义：若把 delta 当全量，累加结果只会剩最后一段
    assert_ne!(AgentEvent::accumulate_text(&events), "world");
}
