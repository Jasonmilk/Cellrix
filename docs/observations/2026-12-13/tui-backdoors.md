# TUI 后门清单（只读盘点 · 2026-12-13）

**口径**：同构要求 = 「TUI 与 WebUI **只读同一份** `SemanticSnapshot`」。
⇒ 凡是**画在屏上、却不在投影里**的内容，就是一个后门（不论内容是记忆还是行动日志）。
第二根轴是内容性质：**记忆内容**（红线，身体/master 不给看）vs **行动日志**（身体做了什么，允许）。

**方法**：从 `ui/src/app.rs` 的绘制路径出发，逐个 grep 它读的字段，再回到
`protocol/src/snapshot.rs` 看该字段是否在投影结构里。**每条都带 `文件:行`**，没有"应该没有"。

## 一、后门（画在屏上、不在投影里）

| # | 屏上内容 | 读的字段 | 内容性质 | 证据 | 结论 |
|---|---|---|---|---|---|
| 1 | **对话正文**（历史消息/输入中/答复） | `state.chat_history()` | **记忆**（人的原话 + 模型输出） | 定义 `state.rs:99`；渲染 `app.rs:1030`（条数）、`app.rs:1319`（身份视图）、`app.rs:1435`（`ChatUiState.history`） | **后门 · 红线相关** |
| 2 | **最后答复 / 失败状态行** | `state.last_response()` | **记忆**（模型说的话） | 字段 `state.rs:101`；写入口 `writers.rs:57`（`set_last_response`）、`writers.rs:171`（`record_failure` 里写）；渲染 `app.rs:1438` | **后门 · 独立来源**（不是从 `chat_history` 派生 ⇒ 堵了 1 它仍在） |
| 3 | **模型私有推理**（thinking 尾巴） | `thinking_tail` / `thinking_chunks` | **记忆**（大脑想了什么 —— 比 1/2 更敏感） | 字段 `app.rs:74-77`；写入 `app.rs:878-894`（流式追加）；渲染 `app.rs:1429`（`ChatUiState.thinking`） | **后门 · 红线最重** |
| 4 | **ProveTrack 时间线** | `state.prove_track().entries` | **行动日志**（工具/判据/裁决链） | 结构 `widgets/prove_track.rs:38-50`；差分 `app.rs:1300-1302`；渲染 `app.rs:1411` | **后门 · 内容合法**（不在投影里 ⇒ 两面仍不同源） |
| 5 | **错误/连接状态**（状态行与面板提示） | `state.error()` | **行动日志**（执行状态） | `state.rs:116`；渲染 `app.rs:1328`、`app.rs:1524`、`app.rs:1542` | **后门 · 内容合法** |

## 二、不是后门（已核对）

| 屏上内容 | 依据 | 证据 |
|---|---|---|
| 面板 / 指标 / 语义树 / 焦点 | 走 `state.snapshot()`（**提案本身就是投影**） | `app.rs:1413`、`app.rs:1695` |
| 侧栏**会话分支** | 来自快照节点 `sessions` 的 `branches` | `app.rs:523-527`（注释与取数都在指向快照） |
| `input_buffer` | **视图状态**：发送后立即清空，不缓存"上次发送的内容" | `handler.rs:118`、`handler.rs:474` 调 `clear_input_buffer`；`writers.rs:66` |
| `chat_scroll` / `think_expanded` / `think_scroll` / `session_sel` / `chat_focused` | 下标/开关，不携带事实拷贝 | `app.rs:88`（`session_sel: Option<usize>`）等 |

## 三、直接回答"为什么 WebUI 显示不出来"

`grid::rows(&SemanticSnapshot)` 只走 `semantic_tree`（`ui/src/grid.rs:21-40`），
而 `protocol/src/snapshot.rs` 里 **`chat` / `thinking` / `response` 零命中**
⇒ 对话与思考**根本不在投影里**。TUI 能显示，是因为它从 1/2/3 三条后门直读 `state`。
**WebUI 是对的，TUI 是破口。**

## 四、结论与后续（未动手）

- 后门 **5 条**（3 条涉记忆红线、2 条是行动日志）；其他都合法。
- 堵 1/2/3 ⇒ 对话与思考从 TUI 消失，**这是预期**（不是回归），直到它们成为协议事实（记忆层 / CI-144 供给）。
- 堵 4/5 ⇒ 行动日志与错误状态也要进投影（或明确"这两类允许本地"并写进判据，由 owner 定）。
- DS 建议的第 4 条判据（现在"对话还在显示" ⇒ 红；堵后变绿）建议写法：
  **屏上出现的对话/思考正文，必须能在 `rows(snapshot)` 里找到；找不到 ⇒ 红**，
  堵完成功时改为具名标记 `[chat:unprojected]`（"对话未进入投影"），而不是空白无提示。
