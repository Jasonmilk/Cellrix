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

/// **M-1 ③（数据层）：工具轨迹必须是"可对账的行"**，不是一段日志。
///
/// 判据：每次调用一行；**结束前 `ok = None`**（运行中 ≠ 失败）；
/// 反样本：只有 End 没有 Start 时**不得**凭空造出一条带 tool 名的"成功"行。
#[test]
fn tool_calls_become_rows_that_can_be_reconciled() {
    let started = |id: &str, tool: &str| AgentEvent::ToolCallStart {
        call_id: id.into(),
        tool: tool.into(),
    };
    let ended = |id: &str, ok: bool| AgentEvent::ToolCallEnd { call_id: id.into(), ok };

    // 运行中：ok 必须是 None
    let live = AgentEvent::tool_trail(&[started("c1", "calc")]);
    assert_eq!(live, vec![("c1".into(), "calc".into(), false, None)]);

    // 正常收尾：同一行被更新，不新增行
    let done = AgentEvent::tool_trail(&[started("c1", "calc"), ended("c1", true)]);
    assert_eq!(done, vec![("c1".into(), "calc".into(), true, Some(true))]);

    // 两次调用 ⇒ 两行，按出现顺序
    let two = AgentEvent::tool_trail(&[
        started("c1", "calc"),
        ended("c1", false),
        started("c2", "weather"),
    ]);
    assert_eq!(two.len(), 2);
    assert_eq!(two[0].3, Some(false), "失败的调用必须记成 false，不是省略");
    assert_eq!(two[1].3, None, "第二次仍在运行中");

    // 反样本：只有 End ⇒ 行里**不得**带 tool 名（不能凭空造"某工具成功"）
    let orphan = AgentEvent::tool_trail(&[ended("c9", true)]);
    assert_eq!(orphan.len(), 1);
    assert_eq!(orphan[0].1, "", "没有 Start 就没有工具名：{:?}", orphan);
}

/// **轨迹文本只有一处渲染规则**（2026-12-06）：面板 / 静态页 / 生产者都用它。
/// 判据：三态各一行；反样本：把"失败"写成 "ended" ⇒ 红。
#[test]
fn tool_trail_lines_render_the_three_states_distinctly() {
    let s = |id: &str, tool: &str| AgentEvent::ToolCallStart { call_id: id.into(), tool: tool.into() };
    let e = |id: &str, ok: bool| AgentEvent::ToolCallEnd { call_id: id.into(), ok };
    let lines = AgentEvent::tool_trail_lines(&[s("c1", "calc"), e("c1", true), s("c2", "weather")]);
    assert_eq!(lines, vec!["c1 calc ended", "c2 weather running"]);

    let failed = AgentEvent::tool_trail_lines(&[s("c3", "rate"), e("c3", false)]);
    assert_eq!(failed, vec!["c3 rate failed"], "失败必须与成功可区分");
    assert_ne!(failed, vec!["c3 rate ended"], "反样本：失败不得渲染成 ended");
}

/// **同一事件在面板与状态栏必须是同一个词**（2026-12-06 实测曾是 `ended` vs `ok`）。
/// 反样本：把状态栏的词改回字面量 ⇒ 红；把 `tool_state_word` 里 `failed` 写成 `ended` ⇒ 上一条判据也红。
#[test]
fn the_panel_and_the_status_bar_name_a_run_state_with_the_same_word() {
    // 面板一侧
    let ended = AgentEvent::tool_trail_lines(&[
        AgentEvent::ToolCallStart { call_id: "c1".into(), tool: "calc".into() },
        AgentEvent::ToolCallEnd { call_id: "c1".into(), ok: true },
    ]);
    let failed = AgentEvent::tool_trail_lines(&[AgentEvent::ToolCallEnd { call_id: "c1".into(), ok: false }]);

    // 状态栏一侧（同一个函数给词）
    let bar_running = AgentEvent::tool_state_word(false, None);
    let bar_ended = AgentEvent::tool_state_word(true, Some(true));
    let bar_failed = AgentEvent::tool_state_word(true, Some(false));

    assert!(ended[0].ends_with(bar_ended), "面板行 {ended:?} 与状态栏词 {bar_ended} 必须同词");
    assert!(failed[0].ends_with(bar_failed), "面板行 {failed:?} 与状态栏词 {bar_failed} 必须同词");
    assert_eq!(bar_running, "running");
    assert_ne!(bar_ended, "ok", "反样本：不得用另一套词（旧实现是 `ok`）");
    assert_ne!(bar_ended, bar_failed, "成功与失败不得同词");
}
