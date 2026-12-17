# Helix-Mind 落地之后：Cellrix 侧待办清单（防腐笔记 · 2026-12-13）

> **2026-12-17 深夜·发送链修复**：owner 报 TUI/Web 均无法发送。Web 页面发的是 `parameters:{text}` 而 manifest/anaphase 契约是 `message`（空消息）⇒ 已改 `{message:text}` 并让 verify 断言收到 `message=hi`；TUI 侧 anaphase projection 的 `active_focus` 还指向已删除节点 `status-action`，导致 `pending_chat` 不置 `input_action`（直接打字无反应）⇒ 已改为 `None` 并让测试要求 active_focus 若 Some 必须是现存节点 id。CI 574 的红在无关的 `p3_real_tui` 20s nano 超时（本地 1.04s 绿，历史 flaky），本轮仅文档改动触发重跑；**CI 575 success**。

> **2026-12-17 晚追加**：2.1 已实跑通过；2.4 已解除 ignore（`chat_geometry_agrees_in_the_fixture`，`MOCK_CONVERSATION=1` 提供协议级 conversation；commit `bca3479`，CI #567 success）。**2.2 也已改写并通过**：`chat_reaches_the_browser_face` 改测 `GET /api/state` 与 TUI 读取同一快照的 `conversation`（同名两条标记），`cargo test --all-features --test chat_reaches_the_browser_face` 1 passed / 0 ignored；旧 `/chat` + `--serve-port` 判据作废；CI #570 success（并已撤旧的 `s1_is_labelled_a_temporary_bridge.rs`）。2.5 **已由 2026-12-15 的部件级判据覆盖**（`thinking_max_rows_is_a_widget_rule.rs`，本轮实跑 1 passed；`expanded_thinking_is_capped`、`think_summary_cap_comes_from_the_setting` 同跑通）——不再欠账；3.2–3.4 已随 12-17 改写完成（`--serve-port` / `s1_is_labelled_a_temporary_bridge.rs` 已无源、已删）；**4 部分完成（2026-12-17 夜）**：`state.chat_history()` 直读 **4→2**——滚动上限与 `view_identity` 改用 `conversation_from_projection`（同提交带回归测试）；其余 `last_response/prove_track/error/thinking_tail` 的 `unprojected_marks` 等用途仍在，不硬降。

> **2026-12-16 更新**：触发条件已发生；owner 已确认写方 **A**（Mind 写内容，anaphase 原样转运）。
> 0.1 / 0.2 / 0.3 与 1.1 已落：字段不是下表旧草案的 `Option<Vec<ChatEntry>>`，而是
> `conversation: Option<ConversationView>`（`entries` 尾窗 + `as_of_seq` 水位 + `has_more`）。
> 1.2 的 thinking/response 仍无字段；2.x、3、4 尚未做。本清单从"现在不要做"转为执行凭据。

> 用途：Helix-Mind 把对话做成**协议事实**之后，Cellrix 这边要做什么——按顺序、带文件:行，
> 免得下一次重新量一遍。**现在不要做**（字段还没有），本文只是待办凭据。
>
> 触发条件：`protocol/src/snapshot.rs` 的 `SemanticSnapshot` 里出现 `conversation` 字段。
> 怎么知道它出现了：`cargo test -p cellrix-cli --test s1_removal_loses_no_conversation -- --ignored`
> 由红转绿即触发（现在是红的）。

## 0. 落地时协议侧要一起改的三处（谁加字段谁负责）

| # | 位置 | 改什么 | 为什么 |
|---|---|---|---|
| 0.1 | `protocol/src/snapshot.rs:7` | 加 `conversation: Option<Vec<ChatEntry>>` + `#[serde(default)]` | 事实要有地方放 |
| 0.2 | `protocol/src/snapshot.rs:99` | 构造函数 `Self { … }` 补 `conversation: None` | 少一个字段直接 `E0063`（实测） |
| 0.3 | `anaphase-helix/src/ci144/mod.rs:3-20` | vendored 副本同步 + 升 `@ <rev>` pin 注释 | 注释与代码形状不许各说各的 |

**不升 `SAP_VERSION`**（`protocol/src/sap.rs:18`，二进制分帧用，与字段无关）。

## 1. Cellrix 侧接入（唯一入口，一处改动）

| # | 文件 | 改什么 |
|---|---|---|
| 1.1 | `ui/src/presentation.rs::conversation_from_projection()` | 从恒返回 `&[]` 改为映射 `snap.conversation` → `&[ChatEntry]`（`seq/role/text` 对齐本地 `ChatEntry`） |
| 1.2 | 同文件 `last_response_from_projection()` / `thinking_from_projection()` / `prove_track_from_projection()` / `error_from_projection()` | 协议里有哪个字段就接哪个；**没有的保持返回"无"**（红线：thinking 属记忆，不该由身体传） |
| 1.3 | `ui/src/app.rs::unprojected_marks()` | 字段到位后对应标记自动消失（三态本就按投影判定，不用手改）——但要**跑一遍确认** |

## 2. 判据翻面（红的转绿，ignore 的解除）

| # | 判据 | 现在 | 落地后 |
|---|---|---|---|
| 2.1 | `cli/tests/s1_removal_loses_no_conversation.rs` | 红（`--ignored`） | **绿** ⇒ 拆 S1 的前提成立 |
| 2.2 | `cli/tests/chat_reaches_the_browser_face.rs` C1/C3 | 红（`--ignored`） | 若仍走 S1 面 ⇒ 绿；若已拆 S1 ⇒ 改写为「`/state` 与 TUI 同源」 |
| 2.3 | `ui/src/app/render_on_demand_tests.rs::thinking_from_the_local_mirror_is_not_drawn_but_named` | 绿（靠"投影无字段"） | 若 thinking 仍不进协议 ⇒ **不变**；若进 ⇒ 改判据 |
| 2.4 | `cli/tests/chat_geometry_agrees_in_the_fixture.rs` | `#[ignore]`（App 级不可达） | 解除 ignore（记录区重新有消息可量） |
| 2.5 | `process_max_rows` 思考块上限 | **具名缺口**（App 级不可达，缺部件级夹具） | 补一条"带活跃轮次"的部件级夹具 |

## 3. 拆 S1（临时桥）的顺序

1. 先让 2.1 绿；
2. 删 `--serve-port` 面与 `cli/src/serve.rs` 里的对话分支（面本身若还要给 WebUI 用就保留，只删对话取自本地的部分）；
3. 删 `cli/tests/chat_reaches_the_browser_face.rs` 或按 2.2 改写；
4. ~~更新 `cli/tests/s1_is_labelled_a_temporary_bridge.rs`~~（**2026-12-17 已删除**：临时桥与 `--serve-port` 源已不存在；判据随桥拆除）。

## 4. 同构棘轮要跟着降（**别忘了**）

`cli/tests/isomorphism_no_fact_reads_in_the_paint_layer.rs` 的 `APP_BASELINE`
（`chat_history:4 / last_response:2 / prove_track:6 / error:2 / thinking_tail:7`）——
每删掉一条本地镜像直读，**基线要同步降**，否则判据红（棘轮只降不升）。
落地后应删的镜像：`state.chat_history`、`state.last_response`、`thinking_tail` 的**绘制相关**用途；
若 `thinking` 不进协议，`thinking_tail` 的采集本身也该停（红线：界面不替大脑保管推理）。

## 5. 别做的事（写下来防手滑）

- 不要为了"让 TUI 里对话还在"去恢复任何直读镜像（那就是把后门装回去）；
- 不要 `grep` Helix-Mind 内部形状来做判据（它要大改，Cellrix 只认协议字段）；
- 不要升 `SAP_VERSION` 来"表示有新字段"（那是分帧版本，不是字段版本）；
- 不要把 `[chat:unprojected]` 改成空白（三态里的"未投影"必须具名，否则与"没说过话"同形）。
