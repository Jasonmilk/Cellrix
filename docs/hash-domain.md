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
| SemanticSnapshot | epoch_time | snapshot.rs:7 | wall-clock 值，重放必漂。**条件触发·必做（非按日历）**：触发词 `impl ViewHashCompute` 命中数 0→≥1，或决定改 `SnapshotWire` 线格式；届时在第一个真实实现里逐字段裁决它进不进哈希域，据结果移入 §1 或 §3 | UNMEASURABLE（**不填日期**：日期只改账本字符串，不改一行代码） |
| SemanticSnapshot | layout_overrides | snapshot.rs:12 | 瞬态排版（`view_hash.rs:9`「排除瞬态排版」）。**与 `epoch_time` 同条执行**：同线格式、同触发（`impl ViewHashCompute` 出现时一并裁决），不单独开工 | UNMEASURABLE（同上，不填日期） |
| AppState | chat_history | state.rs:69 | 现由 UI 累积（写入唯一入口 `writers::push_chat_entry`，携带 `now_hhmm()`）；目标态应由事件流派生。**条件触发·必做**：触发词 = 产品路径要求跨会话/回溯、或 `turn/` 事件族出现、或生产写入方从**现有 2 个**（`handler.rs:127` Driver · `:141` Helix）扩到**第 3 个**；届时改为由事件流重放派生、视图只读消费，并移除写钟 | UNMEASURABLE（同上，不填日期） |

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
| AppState | intent_sink | state.rs:50 | 调用方显式注入的确认落点（period_id / time 由调用方给、不读系统钟）；**不在 `HashContext` 的三个输入里**（`protocol/src/view_hash.rs:11-16`：snapshot / slot_bindings / theme_version）⇒ 结构上进不了视图哈希；`ViewHashCompute` 仓内 **0 实现**（`:19-21` 只有 trait），故只说「不在输入内」，不说「哈希只算 snapshot」 |
| AppState | focus_user_set | state.rs:83 | 交互历史（人是否显式选过焦点），事后不可由快照派生；非事实、不进事件流、本进程内永久 |
| AppState | last_heartbeat | state.rs:47 | **瞬态时间戳**（`Instant`）：判据要它「可重放」等于要求不要心跳 —— 与可靠性要求冲突，故**永久排除**而非欠账 |
| AppState | slot_nodes | state.rs:48 | **布局投影产物**（槽位→节点），几何 ≠ 事实；每次 `compute_layout` 重算，可随时丢弃 |
| AppState | active_slot_nodes | state.rs:49 | 同上（当前槽位活跃节点，属投影选择，可由 `node_rects` 重算） |
| AppState | manual_slot_overrides | state.rs:53 | **交互历史**（人显式切过的槽位），事后不可由快照派生；不进事件流 |

## 4. 计数（脚本会核）
- `--json` 现量给的是：`counted`（枚举到的字段数）· `rows`（三表**合计**行数）· `unclassified` · `noRetire`（未带退休日的条目数组）· `noReason`。
  它**不给**分型分别计数，也**不给**算好的覆盖率 —— 那两项须另算（属另格）。本节因此不存任何计数。
- P0a 能否声称闭合只看 `--strict`；默认绿不代表闭合（债务型仍无真实退休日期 ⇒ 判据第 2 条仍红）。
