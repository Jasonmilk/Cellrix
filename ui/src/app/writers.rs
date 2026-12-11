//! P0d · AppState 的**唯一写入者**（成文 `对比V12.md:496-534`）。
//!
//! 判据是单一性：每个状态字段只有一个写入者。做法与 protocol 侧一致——字段私有，
//! 写只能发生在这里；其它模块拿 getter 读、或提交一次**意图**（本模块的函数）。
//!
//! 本文件是 AppState 直写点的收敛点：任何 `state.<field> = …` / `.push(…)` / `.insert(…)`
//! 都不该出现在别的文件里（P0c 的棘轮 grep + P0d 的写法扫描一起兜）。

use super::state::AppState;
use std::collections::HashMap;
use cellrix_protocol::{NodeType, SemanticSnapshot};
use cellrix_layout::resolve_focus;

/// 槽位 → 该槽里的节点 id 列表（由布局引擎每次算完写回）。
pub fn set_slot_nodes(state: &mut AppState, map: HashMap<String, Vec<String>>) {
    state.set_slot_nodes_inner(map);
}

/// 当前槽位 → 活动节点 id。
pub fn insert_active_slot_node(state: &mut AppState, slot: String, node: String) {
    state.active_slot_nodes_inner_mut().insert(slot, node);
}

/// 司机用 Tab 手动切过的槽位（缓存活动节点）。
pub fn insert_manual_slot_override(state: &mut AppState, slot: String) {
    state.manual_slot_overrides_inner_mut().insert(slot);
}

/// agent 发现列表（追加一个名字）。
pub fn push_active_agent(state: &mut AppState, agent: String) {
    state.active_agents_inner_mut().push(agent);
}

/// agent 发现列表（移除一个名字）。
pub fn retain_active_agent(state: &mut AppState, keep_not: &str) {
    state.active_agents_inner_mut().retain(|a| a != keep_not);
}

/// cockpit 投影（外部 agent 活快照）。
pub fn set_cockpit(state: &mut AppState, cockpit: Option<cellrix_protocol::AgentSnapshot>) {
    state.set_cockpit_inner(cockpit);
}

/// P0d B 批（标量）：唯一写入者
pub fn set_zen_mode(state: &mut AppState, v: bool) { state.set_zen_mode_inner(v); }
pub fn set_mouse_capture(state: &mut AppState, v: bool) { state.set_mouse_capture_inner(v); }
pub fn set_pending_chat(state: &mut AppState, v: bool) { state.set_pending_chat_inner(v); }
/// 人是否显式动过焦点（Tab / 鼠标点击 / 槽位切换时置位）。
pub fn set_focus_user_set(state: &mut AppState, v: bool) { state.set_focus_user_set_inner(v); }

/// P0d B 批（标量二组）：唯一写入者
pub fn set_snapshot(state: &mut AppState, v: Option<cellrix_protocol::SemanticSnapshot>) { state.set_snapshot_inner(v); }
pub fn set_active_view(state: &mut AppState, v: super::state::ActiveView) { state.set_active_view_inner(v); }
pub fn set_error(state: &mut AppState, v: Option<String>) { state.set_error_inner(v); }
pub fn set_current_agent(state: &mut AppState, v: Option<String>) { state.set_current_agent_inner(v); }
pub fn set_last_heartbeat(state: &mut AppState, v: std::time::Instant) { state.set_last_heartbeat_inner(v); }
pub fn set_last_response(state: &mut AppState, v: Option<String>) { state.set_last_response_inner(v); }
pub fn set_input_action(state: &mut AppState, v: Option<String>) { state.set_input_action_inner(v); }

/// 取走当前输入缓冲（发送时用；**只有这里能取**）。
pub fn take_input_buffer(state: &mut AppState) -> String { std::mem::take(state.input_buffer_mut()) }

/// 输入缓冲区（方法式修改也只要这一处）：逐字符输入 / 回退 / 清空 / 拼串。
pub fn push_input_char(state: &mut AppState, c: char) { state.input_buffer_mut().push(c); }
pub fn pop_input_char(state: &mut AppState) { state.input_buffer_mut().pop(); }
pub fn clear_input_buffer(state: &mut AppState) { state.input_buffer_mut().clear(); }
/// 删掉末尾一个「词」（连它前面的空白一起删）——行编辑里的 Ctrl+W。
/// 不引入光标：只在缓冲尾部工作，所以**不需要新状态**（AppState 字段数不变）。
pub fn pop_input_word(state: &mut AppState) {
    let buf = state.input_buffer_mut();
    while buf.ends_with(char::is_whitespace) {
        buf.pop();
    }
    while let Some(c) = buf.chars().last() {
        if c.is_whitespace() {
            break;
        }
        buf.pop();
    }
}
pub fn push_input_str(state: &mut AppState, s: &str) { state.input_buffer_mut().push_str(s); }
/// 会话记录（只有这里能追加）。
/// 流式增量：追加到**最后一条 Helix 记录**（M-1 ② 的可见出口）。
///
/// 不新增状态：`message_id` 不落盘，靠"最后一条"定位——工具事件若插进来会打断这段流，
/// 这条具名局限写在这里，等有真实交错再补标识。
pub fn append_stream_delta(state: &mut AppState, delta: &str) {
    if let Some(last) = state.chat_history_mut().last_mut() {
        if last.who == super::state::ChatWho::Helix {
            last.push_text(delta);          // 正文块
        }
    }
}

/// 思考增量进**同一条消息的 Reasoning 块**（2026-12-11 · 块模型）。
pub fn append_thinking_delta(state: &mut AppState, delta: &str) {
    if let Some(last) = state.chat_history_mut().last_mut() {
        if last.who == super::state::ChatWho::Helix {
            last.push_reasoning(delta);
        }
    }
}

/// **动作失败时状态行说什么**（纯函数，两向可判）：
/// 若失败是 `recoverable` 且**事件流已经产出正文**，那是"答案另有来源"，不是错误；
/// 显示成红叉会让用户以为没答。否则照旧报错。
pub fn failure_status(error: &str, recoverable: bool, stream_produced: bool) -> String {
    if recoverable && stream_produced {
        "[chat:stream] 答案由事件流提供".to_string()
    } else {
        format!("✗ 发送失败: {error}")
    }
}

pub fn push_chat_entry(state: &mut AppState, entry: super::state::ChatEntry) { state.chat_history_mut().push(entry); }

/// **流式事件写进消息的唯一入口**（2026-12-11 · F5 余项）：末尾没有助手记录就先建一条。
///
/// 建记录的理由是内容无处可去（思考常比正文先到，工具结果也可以先到）；
/// **不**在建记录的理由是「流开始了」——那就是一条空记录，
/// 失败时它会留在对话里变成一个空气泡（F5 余项）。
pub fn ensure_helix_tail(state: &mut AppState) {
    let needs = state
        .chat_history()
        .last()
        .map(|e| e.who != super::state::ChatWho::Helix)
        .unwrap_or(true);
    if needs {
        push_chat_entry(
            state,
            super::state::ChatEntry::new(
                super::state::ChatWho::Helix,
                super::handler::now_hhmm(),
                String::new(),
            ),
        );
    }
}

/// **本轮是否真的答了**：末尾助手记录的**可见正文非空**。
/// 空记录 / 只有思考 / 只有工具都不算——它们不是「答案已由事件流提供」。
pub fn last_turn_has_answer_text(state: &AppState) -> bool {
    state
        .chat_history()
        .last()
        .map(|e| e.who == super::state::ChatWho::Helix && e.has_answer_text())
        .unwrap_or(false)
}

/// **丢掉末尾的空助手记录**（返回是否丢掉）：失败不新增记录，也不留空记录。
/// 只删「一个字都没说」的那条；有思考/工具/正文的记录一律不动（那是发生过的事实）。
pub fn drop_blank_helix_tail(state: &mut AppState) -> bool {
    let blank = state
        .chat_history()
        .last()
        .map(|e| e.who == super::state::ChatWho::Helix && e.is_blank())
        .unwrap_or(false);
    if blank {
        state.chat_history_mut().pop();
    }
    blank
}

/// **失败落点的唯一入口**（2026-12-11 · F5）：
/// ① 判「答了没有」按**正文非空**（不是「有没有记录」）；
/// ② 对话记录里**不留空助手记录**；
/// ③ 失败信息**只进状态行**（不进正文：正文是模型说的话）。
pub fn record_failure(state: &mut AppState, error: &str, recoverable: bool) {
    let stream_produced = last_turn_has_answer_text(state);
    drop_blank_helix_tail(state);
    set_last_response(
        state,
        Some(failure_status(error, recoverable, stream_produced)),
    );
}

/// **哪些节点可以拿焦点**（唯一实现）。
///
/// 两条过滤必须在一起，否则会出现"读数说焦点在 A、TUI 的焦点在 B"：
/// ① 节点类型可聚焦（`StateTree`/`TextPanel`/`ActionButton`/`CodeDiff`/`Unknown`）；
/// ② **本帧会出现**——用布局用的同一个条件函数 `cellrix_layout::holds` 求值。
///
/// 为什么抽成函数：`cli snapshot` 的读数过去自己 `rebuild(all_node_ids)`，把**条件挡下的节点**
/// 也算成候选 ⇒ 它的 `Focus:` 行与 TUI 的实际焦点**不是同一个判据**（2026-12-11 实测：
/// 读数 `Focus: guarded_1`，而本帧只画了 3 个节点）。仪器与实现必须同源，否则"读到的就是另一个量"。
pub fn focusable_ids(snap: &SemanticSnapshot) -> Vec<String> {
    snap.semantic_tree()
        .iter()
        .filter(|n| {
            matches!(
                *n.node_type(),
                NodeType::StateTree
                    | NodeType::TextPanel
                    | NodeType::ActionButton
                    | NodeType::CodeDiff
                    | NodeType::Unknown
            )
        })
        .filter(|n| cellrix_layout::holds(n, snap.metrics()))
        .map(|n| n.id().to_string())
        .collect()
}

/// Snapshot 到达时的**唯一焦点决议入口**（2026-12-03 · 焦点契约补缝）。
///
/// 收口前这里散在 `app.rs`：`rebuild(focusable_ids, current_focus)` 从不读
/// `snap.active_focus()`，首帧遂落到 `nodes.first()`（anaphase 的
/// `cognitive-loop` StateTree）；随后 `pending_chat` 又把焦点改成
/// `needs_input` 按钮并置 `input_action`，Enter 被聊天框吃掉，永远到不了
/// `handler.rs` 的确认派发。两处派生都不是 agent 声明的那个事实。
///
/// 现在：事实单源 = snapshot 的 `active_focus`；优先级由纯函数
/// `cellrix_layout::resolve_focus` 一处裁决；**首帧缺省不算人的选择**。
pub fn apply_snapshot_focus(state: &mut AppState, snap: &SemanticSnapshot) {
    let user_focus = if state.focus_user_set() {
        state.focus_manager().current_focus().map(|s| s.to_string())
    } else {
        None
    };
    let (candidates, target) = focus_decision(snap, user_focus.as_deref());
    focus_manager_mut(state).rebuild(candidates, target.as_deref());
}

/// **焦点的唯一决议**（候选集 + 落点），app 与 `cli snapshot` 读数都走它。
///
/// 抽出来的理由（2026-12-11 实测）：`cli snapshot` 过去自己 `rebuild(全部节点 id, None)`，
/// 于是它的 `Focus:` 行**不是** TUI 的判据——读数 `Focus: guarded_1`，而该节点被 `when` 挡下、
/// 本帧根本没画。仪器与实现不同源时，"读到的就是另一个量"。
pub fn focus_decision(
    snap: &SemanticSnapshot,
    user_focus: Option<&str>,
) -> (Vec<String>, Option<String>) {
    let candidates = focusable_ids(snap);
    /* 可激活兜底：Enter 要能派发，落点不能是 StateTree / TextPanel。
     * **不必再滤一次条件**：`resolve_focus` 的 `valid()` 要求落点 ∈ 候选集，
     * 而候选集已经滤过「本帧会出现」⇒ 条件不成立的按钮跑到这里也落不下去。
     * （2026-12-11 实测：给这里加条件过滤后，删掉它的变异**没有一条用例能杀** ⇒ 那是冗余分支，不留。） */
    let activatable_first = snap
        .semantic_tree()
        .iter()
        .find(|n| *n.node_type() == NodeType::ActionButton)
        .map(|n| n.id().to_string());
    let target = resolve_focus(
        &candidates,
        activatable_first.as_deref(),
        user_focus,
        snap.active_focus(),
    );
    (candidates, target)
}

/// 嵌套结构的写入（焦点管理器 / ProveTrack 视图状态）：也只有这一处。
pub fn focus_manager_mut(state: &mut AppState) -> &mut cellrix_layout::FocusManager { state.focus_manager_mut() }
pub fn prove_track_mut(state: &mut AppState) -> &mut crate::widgets::prove_track::ProveTrackViewState { state.prove_track_mut() }
