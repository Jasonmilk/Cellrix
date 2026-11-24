# hash_domain（P0a · 显式域 + 排除清单）

> 出处：`docs/Cellrix-里程碑与验收标准-对比V12.md:401-433`（P0a）。本文件是 **`hash_domain` 的唯一落纸定义**；
> 判据脚本 `tools/p0a_domain_check.js` 逐字段核本表，**表里没有的字段 = 未归类 = 红**。
> 域的定义：`hash_domain = state_tree − 排除清单`，排除项必须分型（**债务型**带退休日期 / **边界型**写为何永久）。

## 1. 域内（`in`）
| 结构 | 字段 | 出处 |
|---|---|---|
| SemanticSnapshot | status | protocol/src/snapshot.rs:8 |
| SemanticSnapshot | semantic_tree | protocol/src/snapshot.rs:10 |
| SemanticSnapshot | active_focus | protocol/src/snapshot.rs:11 |
| SemanticSnapshot | pfp | protocol/src/snapshot.rs:20 |
| SemanticSnapshot | sap | protocol/src/snapshot.rs:28 |
| SemanticNode | id | protocol/src/snapshot.rs:34 |
| SemanticNode | node_type | protocol/src/snapshot.rs:35 |
| SemanticNode | label | protocol/src/snapshot.rs:36 |
| SemanticNode | content | protocol/src/snapshot.rs:37 |
| SemanticNode | slot_binding | protocol/src/snapshot.rs:38 |
| SemanticNode | focused | protocol/src/snapshot.rs:39 |
| AppState | snapshot | ui/src/app/state.rs:36 |
| AppState | focus_manager | ui/src/app/state.rs:46 |
| AppState | last_response | ui/src/app/state.rs:71 |
| HashContext | snapshot | protocol/src/view_hash.rs:12 |
| HashContext | slot_bindings | protocol/src/view_hash.rs:14 |
| HashContext | theme_version | protocol/src/view_hash.rs:15 |

## 2. 债务型排除（`debt`）——必须带退休日期
| 结构 | 字段 | 出处 | 为什么是债务 | 退休日期 |
|---|---|---|---|---|
| SemanticSnapshot | epoch_time | snapshot.rs:7 | wall-clock 值，重放必漂 | UNMEASURABLE（owner 未定；本节不编日期） |
| SemanticSnapshot | layout_overrides | snapshot.rs:12 | 瞬态排版（`view_hash.rs:9`「排除瞬态排版」） | UNMEASURABLE（同上） |
| AppState | last_heartbeat | state.rs:47 | `Instant` 单调时钟，跨进程不可重放 | UNMEASURABLE（同上） |
| AppState | slot_nodes | state.rs:48 | `HashMap` 迭代序 | UNMEASURABLE（同上） |
| AppState | active_slot_nodes | state.rs:49 | `HashMap` 迭代序 | UNMEASURABLE（同上） |
| AppState | manual_slot_overrides | state.rs:53 | `HashSet` 迭代序 | UNMEASURABLE（同上） |
| AppState | chat_history | state.rs:69 | 现由 UI 累积；目标态应由事件流派生 | UNMEASURABLE（同上） |

## 3. 边界型排除（`boundary`）——写明为何永久
| 结构 | 字段 | 出处 | 为何永久排除 |
|---|---|---|---|
| SemanticSnapshot | metrics | snapshot.rs:9 | 外部观测度量，事件流无法重建（外部世界不在账本里） |
| AppState | cockpit | state.rs:39 | 外部 agent 活快照，随轮询变化 |
| AppState | prove_track | state.rs:42 | 外部 Tuck 链投影，活状态 |
| AppState | active_view | state.rs:44 | UI 活状态，非事实 |
| AppState | error | state.rs:45 | 活状态（本次进程内的一次性错误） |
| AppState | is_zen_mode | state.rs:54 | UI 活状态 |
| AppState | mouse_capture | state.rs:55 | 终端活状态（受终端能力影响） |
| AppState | active_agents | state.rs:56 | 活状态（来自运行时发现） |
| AppState | current_agent | state.rs:57 | 活状态 |
| AppState | input_action | state.rs:61 | 未提交意图（可被拒绝，T1 之外） |
| AppState | chat_focused | state.rs:65 | 活状态 |
| AppState | input_buffer | state.rs:66 | 未提交文本（提交后才成事实） |
| AppState | pending_chat | state.rs:76 | 启动一次性标记 |

## 4. 计数（脚本会核）
- 域内 **17** · 债务型 **7** · 边界型 **13** = **37**
- 债务型带真实退休日 **0/7**（全部 `UNMEASURABLE`）⇒ **P0a 判据第 2 条仍红**，不得声称 P0a 闭合。
