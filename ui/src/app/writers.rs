//! P0d · AppState 的**唯一写入者**（成文 `对比V12.md:496-534`）。
//!
//! 判据是单一性：每个状态字段只有一个写入者。做法与 protocol 侧一致——字段私有，
//! 写只能发生在这里；其它模块拿 getter 读、或提交一次**意图**（本模块的函数）。
//!
//! 本文件是 AppState 直写点的收敛点：任何 `state.<field> = …` / `.push(…)` / `.insert(…)`
//! 都不该出现在别的文件里（P0c 的棘轮 grep + P0d 的写法扫描一起兜）。

use super::state::AppState;
use std::collections::HashMap;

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
