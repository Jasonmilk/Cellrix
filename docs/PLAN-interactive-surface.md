# 交互面计划草案 v2（owner 已批：先把结论落为预案）

> **状态**：**预案（v2）**。owner 2026-12-04：「同意你的建议，把结论都先作为预案落下，避免知识腐烂」。
> 本文件不含日期排期、不写"通过"。**凡是没跑出读数的，一律标"待验映射假设"。**
> **落点**：Cellrix。不进 phyt-DNA、不进 helix-mind 权威卷（母仓只收方法、不收转述）。

---

## 0. 定位（owner 五条，逐条照录）

1. 生态是**微服务形态**，可独立运行；不启动 Cellrix 生态照样跑。
2. **Cellrix 只是一个观察与交互窗口之一**。
3. **Cellrix 真正的价值是「碳硅同构」——无损耗交流。**
4. **TUI 只在"视觉表达"时才需要**；对硅基，结构化事件（CI-144 / AG-UI）已足够。
5. **交互体验底线：不低于 DSH 与 AG-UI。**

## 1. 后果与原则

| # | 内容 |
|---|---|
| A | **界面是纯客户端**：只消费事件流，不持有权威状态（焦点等交互历史是唯一具名例外） |
| B | **一切能力必须能"无界面判定"** |
| C | **界面可缺席、可重连** |
| **D** | **留槽位**：对已知会来的未来（社交渠道 / 唤醒调度 / 第二窗口），现在只留**最小接缝**，不建实现；判据是**将来接入不需要改调用点** |

## 2. 五区布局契约（区域是数据，不是代码）

`conversation`（消息流）· `chat`（输入）· `sidebar`（会话/区域列表）· `trajectory`（**证轨**）· `status`（生命周期与回执）。
现状：三槽写死（`sidebar`/`main`/`bottom`，`layout/src/layout_engine.rs:33-38`）⇒ 五区与多窗口都必须先让区域成数据（S6/M-2）。

## 3. 槽位清单（S 系列）

### S1 · 事件枚举可增量扩展
- **现状**：`AgentEvent` **4 变体**（`Manifest`/`Snapshot`/`Heartbeat`/`StreamError`），`#[serde(tag="event",content="data")]`（`protocol/src/agent_event.rs`）；版本门 `transport/src/version.rs`（"版本不等就拒绝，**不静默降级**"，`PROTOCOL_VERSION = 1`）。
- **口径两条**：**变体 = 语义**（发生了什么）；**来源 = 信封字段**（哪个渠道/窗口）。
  ⇒ 将来加"社交渠道"不新增变体，只填信封。
- **判据三条**（三条缺一即假绿）：
  1. 未知 tag ⇒ 收到 `StreamError`，消息**含解码原因**；
  2. 之后**不再有新事件**（流终止）——拒绝是**终止性**的；
  3. **`event_tx` 与 `response_tx` 两条 channel 都收到 `Err`** —— 只发一条会退化成 `timeout` 兜底，把时间轴重新拉进信号路径。
     （实测链路：`transport/src/protocol.rs:94/96` 解码 Err → `transport/src/stdio.rs:124-125` 两条 channel + `break` → `ui/src/app/dispatcher.rs:27-31` 转 `StreamError`。）
- **授权**：①（只加测试与错误分支，不改枚举）。

### S2 · 事件源可插拔（UI 侧）
- **现状**：`App` 只吃 `mpsc::Receiver<AgentEvent>`（`ui/src/app.rs:37`）。
- **为什么必须有**：`stdio` 用 `#[serde(untagged)]`「先试 Event、再试 Response」分辨回执与事件（`transport/src/stdio.rs:21-29`）——**试序本身是耦合点**：将来若某变体形状与某响应相似，会被误分类且判据看不见。来源必须与类型分开编码。
- **判据**：同一份事件序列从**两个不同来源**注入 ⇒ 屏上**逐字相同**、且只触发一次。
- **授权**：①。

### S3 · 审批请求对象化（anaphase）——**待验映射假设**
- **现状**：`ApproveFn = Arc<dyn Fn(&str,&[String]) -> ApprovalOutcome>`（`../anaphase-helix/src/hitl.rs:184`）——**同步、无 id、无有效期**；四类结果已有（`allowed_once`/`cancelled`/`rejected`/`unavailable`）。
- **仓内已有两个"形状先例"（不是实现）**：
  - `ActionResponse::Pending { poll_id }`（`protocol/src/action.rs:19`）：**预留的异步回执形状**，全仓 **1 处定义、0 消费** ⇒ 判 **UNMEASURABLE，不是绿**；
  - `Pairing { expires_at }`（`../anaphase-helix/src/bind.rs`，`PAIR_TTL_SECS = 600`）：配对码 10 分钟 TTL ⇒ **过期语义的形状先例**，对象是配对码、**不是审批**。
- **要留**：审批请求带 `approval_id` + 到期；旧回调保持兼容（`from_bool` 就是兼容先例）。
- **判据**：既有单回调路径**一条不退化**；事件行出现 `approval_id` 与到期字段。
- **授权**：**②（动 anaphase 审批面）**。

### S4 · 触发来源可记录（anaphase）——**待验映射假设**
- **现状**：`run_cycle(&mut self, user_input: &str)`（`../anaphase-helix/src/run_cycle/mod.rs:785`）**不记录"谁触发"**。
- **判据**：两条不同触发路径的周期事件**可区分**；既有字段不变。**授权**：②。

### S5 · 凭证按标签取用（Tuck）
- **现状**：`IdentityLabel` / `Credential`（`../Tuck/crates/tuck-core/src/credential.rs:108,178`）+ L2 出网前替换上游凭据（对象=LLM key）。
- **要留**：**什么都不做**，只记录——将来社交 cookie 复用同一 label 机制；另造一套即违反本条。**授权**：①。

### S6 · 区域可扩（布局契约）
- **现状**：三槽写死。**要留**：区域成数据（M-2）。**判据**：加第 4 区**不改布局代码**；两次布局 `node_rects` 逐字相等。**授权**：①。
- **唯一"已坐实"的复用先例**：`ADR-0021:145` E2 逐字——"自造「格／格谱」= 重复发明协议已有的 `GridSlot`/`GridDefinition`"。

## 4. 里程碑与优先级

| 优先 | # | 里程碑 | 判据 | 授权 |
|---|---|---|---|---|
| **P0** | S1 | 未知变体行为（三条判据） | 见 S1 | ① |
| **P0** | S6/M-2 | 布局契约（区域成数据） | 加区不改代码；`node_rects` 逐字相等 | ① |
| **P0** | M-5 | **headless 可判定** | 界面不启动，证轨仍完整可对账 | ① |
| **P0** | S2 | 事件源可插拔 | 两来源 ⇒ 逐字相同、只触发一次 | ① |
| **P1** | M-1 | AG-UI 投影 + 生命周期收尾 | 末条 `RUN_FINISHED`；缺 end ⇒ 状态栏「未收尾」 | **②**（扩枚举 + 版本门） |
| **P1** | M-3 | 局部渲染两档（内容=节点 / 几何=槽） | `nodes_repainted` 收敛 `[0,0,0]`；改 1 节点 ⇒ 恰好 1 | ① |
| **P2** | M-4 | WebUI 同构 | 两端节点 id 集合相等 | **②**（owner 已就"可以开面"表态；**登记未完成前不动**，见 §4.11） |
| **P2** | S3 / S4 | anaphase 两槽 | 见上 | **②** |
| **P2** | M-6 | 重连/缺席恢复 | 断开重连不丢不重 | **②** |
| **P3** | S5 | 凭证标签（只记录） | — | ① |

**排序理由**：P0 全是"现在最便宜、将来最贵"的接缝；P1 是体验下限；P2 跨进程/跨端。

## 4.5 第一性原理三问（每个里程碑在解决什么问题；不造什么轮子）

> owner 2026-12-04：「保持对计划的批判性思维…知道自己在解决什么问题，而不是无脑落地；避免重复造轮子。」
> 任何一格若答不出这三问，就不该开工。

| # | 解决什么问题（不是"做什么"） | 复用谁（不再造一遍） | 什么现象说明我们想错了 |
|---|---|---|---|
| S1 | 加一个事件类型会**破坏老客户端**，而且是静默破坏 | 既有 `transport/src/version.rs` 版本门 + `dispatcher` 的 Err→StreamError；**不造新的错误通道** | 需要改 `PROTOCOL_VERSION` 才能测（说明判据绑在版本号上而非行为上） |
| S2 | 渠道一多，**来源与类型混在一条管道里**，靠试序猜 | 现有 `mpsc::Receiver<AgentEvent>`；**不造第二条事件总线** | 为接第二个来源必须改 `App`/`run_loop`（说明接缝没留对） |
| S6/M-2 | 加一个区域要**改布局代码**（牵一发动全身） | `ADR-0021:145` 判过的 `GridSlot`/`GridDefinition`；**不自造"格谱"** | 出现第二种布局描述格式（两套真源） |
| M-1 | 界面看不到**生命周期**：不知道它跑完没、错在哪一步 | anaphase 既有 AG-UI 21 类事件（SSOT）；**不在 UI 里重新定义一套阶段名** | UI 里出现自己命名的阶段（与 agent 侧不一致） |
| M-3 | 一有变化就**整棵树重画**，硅基无从知道"变了什么" | 既有渲染树 + 逐 cell 双轨判据；**不重写 ratatui diff** | 判据只剩"字节变少了"（那是终端层，不是语义层） |
| M-5 | **界面成了唯一判据**（关掉界面就说不清系统好坏） | 既有证轨（session events / Tuck 审计）；**不造第二套日志** | 某能力只有界面能证明 |
| M-4 | 第二个投影会**各写一套**，长期双真源 | 同一份契约 + 同一套脏模型 | 两端节点 id 集合不相等 |
| S3 | 远程审批将来要改**所有调用点** | `Pending{poll_id}` 预留槽 · `../anaphase-helix/src/bind.rs` 600s TTL 形状；**不造第二套凭证/过期机制** | 出现与配对码 TTL 并行的第二套过期语义 |
| S4 | 唤醒调度将来**无法归因**"是谁触发的" | 既有周期事件行；**不新开一条记账流** | 需要在日志文本里 grep 才能区分触发源 |
| M-6 | 断开重连会**丢/重** | `VISION:443-448` P1 的 Outbox/序号（唯一大刀）；**不自建轻量副本** | 自己写了一版 Outbox（与 P1 分叉） |

## 4.6 P0 落地读数（append-only 追加，2026-12-05）

| 格 | 判据落点 | 反样本（都真红） | 读数 |
|---|---|---|---|
| **S1** | `protocol/tests/unknown_event_tag.rs` · `transport/tests/unknown_event_stops_the_stream.rs` | ①加 `#[serde(other)]` ⇒ 红（不再具名）②`break`→`continue` ⇒ 红（流未终止）③只发一条 channel ⇒ 红（退化成 `stream ended before response`） | 3 条全绿 |
| **S2** | `ui/src/app/render_on_demand_tests.rs::the_same_events_from_two_sources_paint_identically` | first-wins（只认第一帧）⇒ 红（最后一帧不是 gamma） | 绿 |
| **M-5** | `cli/tests/headless_reconciliation.rs`（**无 TTY**，管道输出） | 让 `paint_b` 与 `paint_a` 分叉 ⇒ 红（两画家不一致） | 绿 |
| **S6/M-2（布局半边）** | `layout/tests/regions_are_data.rs`：五区**全由数据声明**（`GridDefinition` / `GridSlot` / `SlotConstraint`），引擎**一行未改** | `slots.truncate(3)`（假装常量三槽）⇒ 红 | 绿 |

**重要读数（省掉一大块工作）**：协议与引擎**早就有**显式网格契约（`protocol/src/manifest.rs:38-60` · `layout/src/layout_engine.rs:258` `build_slots_from_grid`），
所以「区域成数据」**不需要新契约**——加一个区域＝加一个 `GridSlot`。
**M-2 剩下的一半「让产出方真的发这份数据」已落地（2026-12-06）**，但**"两端"要说准**：
**真生产侧只有一处** —— `../anaphase-helix/src/ci144/server.rs:43`（`make_manifest`，`GridDefinition` 构造点；`../anaphase-helix/src/ci144/mod.rs:78` 只是类型字段）。
Cellrix 侧是 `mock-agent/src/main.rs:324`，那**是夹具 agent（不是生产生产者）**。判据各一条，
两仓 `GridDefinition` 各 2 处命中，判据与变异各就位。原句写"②需 owner 批"，按现量更正。

**S1 的一条口径修正（记录在案）**：判据 ③ 不能用**时间**分辨"两条 channel 都收到 Err"与"发送端被 drop"——两者都很快返回；
唯一可分辨的是**消息内容**（前者带解码原因，后者是 `stream ended before response`）。

## 4.7 M-3 局部渲染两档 · 落地读数（append-only 追加，2026-12-05）

| 读数 | 判据落点 | 反样本（真红） |
|---|---|---|
| **同内容重复画 ⇒ `nodes_repainted == 0`**（复用上一帧单元格，连样式一起拷回） | `ui/src/renderer.rs::only_the_changed_node_is_repainted_and_the_result_is_identical` | 脏判定恒 `true` ⇒ **红**（实得 2） |
| **只改一个节点 ⇒ 恰好 1**（内容脏 = 节点级） | 同上；改的是**不影响布局**的字段（`label`） | — |
| **几何变化 ⇒ 整帧重画**（几何脏 = 槽级） | 同上（尺寸 90×24 → 70×20） | — |
| **正确性**：复用后的缓冲 == 全新渲染器不跳过 | 同上，逐字比较 `painted_rows` | 复用时不拷单元格 ⇒ **红**（`复用不得改变画面`） |

**口径两条（本轮实测踩出来的）**

1. **"内容脏"必须只动不影响布局的字段**：我第一版改 `ActionButton.content` 的结构（去掉 `needs_input`），结果布局高度从 9 变 3 ⇒ 重画 2 个。那是**几何脏**，不是内容脏 —— 判据改成改 `label`，才真正只测内容。
2. **全局指纹必须含"选区是否存在"**：否则清掉选区后，复用上一帧单元格会把高亮带回来（与 P1.2 的残影同一族）。已并入 `global_input_key`。

## 4.8 M-1 补丁草稿（**已实现 v2 七变体**；面板与 Envelope 仍未做，前者需面、后者需口径）

> **2026-12-06 状态更正**：本节原先标"未实现"。实际已落：`AgentEvent` 追加 7 变体、`PROTOCOL_VERSION=2`、
> anaphase vendored 副本同批（K18 绿）、三条判据（生命周期/流式累加/工具轨迹）各有反样本；see §4.9。
> 仍**未做**的只有两件：③ 的**UI 面板**（需新的可见面 ⇒ ②）与 `source` **信封字段**（`tag+content` 容不下第三个键 ⇒ 口径未定）。

> 本节的目的是**把爆炸半径先量清楚**，而不是先动手。读数全部当轮直连正本。

### 4.8.1 现状读数（决定工作量大小的三个数）

| 读数 | 值 | 意义 |
|---|---|---|
| **agent 侧已投影的 AG-UI 类** | **8 类**（`RUN_STARTED` · `TEXT_MESSAGE_START/CONTENT/END` · `RUN_FINISHED` · 工具类 3 个）——`../anaphase-helix/src/agui.rs::project` | **投影规则已经存在**，不用在 UI 里重写一套 |
| **未覆盖（具名）** | **23 类**（`UNCOVERED` 常量逐字列出：`STATE_*` / `REASONING_*` / `SUBAGENT_*` / `ACTIVITY_*` / `RAW` / `CUSTOM` / `RUN_ERROR` / `STEP_*` / `*_CHUNK` …） | 这些**本轮不映射**，且必须显式具名（不许"看起来全支持"） |
| **`AgentEvent` 变体** | Cellrix 4 个；anaphase **vendored 副本** 4 个（`src/ci144/mod.rs:26`） | **加变体＝两仓同时改**，否则 K18 判据红（`../anaphase-helix/tests/ci144_vendored_consistency.rs`，要求**逐字段含顺序**一致） |

### 4.8.2 建议的新变体（**追加**，不改既有顺序）

| 变体 | 载荷（与 AG-UI 对齐的最小集） | 说明 |
|---|---|---|
| `RunStarted { thread_id, run_id }` | 两个 id | 生命周期左端 |
| `TextMessageStart { message_id, role }` | | 流式三段之一 |
| `TextMessageContent { message_id, delta }` | `delta` 是**增量**，不是全量 | UI 累加；与 Snapshot 的正文**不互替** |
| `TextMessageEnd { message_id }` | | |
| `ToolCallStart { call_id, tool }` · `ToolCallEnd { call_id, ok }` | | 证轨面板用 |
| `RunFinished { thread_id, run_id }` | **不带 verdict**（`../anaphase-helix/src/agui.rs` 明确：`verdict` 不是 AG-UI 的 `result/outcome`，不猜） | 生命周期右端 |

**顺序敏感**：K18 要求 msgpack **数组序**逐字段一致 ⇒ **只能追加在末尾**，不许插在中间（会改既有索引）。

### 4.8.3 爆炸半径（谁必须同时改）

| 位置 | 为什么 |
|---|---|
| `Cellrix/protocol/src/agent_event.rs` | 加变体；`PROTOCOL_VERSION` 1 → 2 |
| `../anaphase-helix/src/ci144/mod.rs` | **vendored 副本同步**（否则 K18 红） |
| `mock-agent` · `../anaphase-helix/src/ci144/server.rs` · `cli` 的 slice 传输 | 生产者侧：至少要让"发新事件"可行（否则新变体永远没人发） |
| `ui/src/app.rs`（4 处 `AgentEvent::`）· `ui/src/app/dispatcher.rs` · `transport/src/uds/session.rs` · `transport/src/stdio.rs` | 消费侧 match 需要新增分支（编译器会点出来） |

### 4.8.4 版本门与老客户端行为（S1 已就绪，可直接复用）

- `transport/src/version.rs` 已有"**版本不等就拒绝，不静默降级**"；老客户端连新 agent ⇒ 明确拒绝并报两端版本。
- 新客户端连老 agent ⇒ 老 agent 不发新变体 ⇒ 前端显示"无生命周期事件"，**不得假装有**。
- 判据：`unknown_event_stops_the_stream`（已存在）覆盖"老客户端遇到新 tag" ⇒ 具名错误 + 流终止 + 两条 channel。

### 4.8.5 判据（M-1 本体，三条）

| # | 判据 | 反样本 |
|---|---|---|
| 1 | **生命周期配对**：`RunStarted` 与 `RunFinished` 成对；缺 `RunFinished` ⇒ 状态栏显式「**未收尾**」 | 删掉 `RunFinished` ⇒ 仍显示"已完成" ⇒ 红 |
| 2 | **流式正文可累加**：`TextMessageContent` 的 delta 累加结果 == 同一轮 `Snapshot` 里的正文 | 把 delta 当全量覆盖 ⇒ 红 |
| 3 | **工具调用可见**：`ToolCallStart/End` 在证轨面板出现且可回指 `call_id` | 面板只显示"工具运行中"而无 id ⇒ 红 |

### 4.8.6 一个**没解决**的问题（不夹带）

`S2` 要求"来源=信封"，但 `#[serde(tag="event", content="data")]` **不允许第三个平行键**。
候选：(a) 不动协议，来源放**传输层帧头**（需改 framing）；(b) 新增一个 `Envelope { source, event }` 且视为 v2 的一部分；(c) 暂不做，来源由"哪条 channel 来的"隐式决定（**最弱**，但零成本）。
⇒ **本节不选**，等 M-1 真开工时一并裁。

### 4.8.7 结论

**成本可估**：8 类映射 + 4 个变体 + 一次跨仓同步（K18）+ 版本门（已有）+ 三个判据。
**风险**：老客户端会在升级点**明确拒绝**（fail-closed），这是设计，不是缺陷；但**必须提前告知**。

## 4.9 M-1 落地读数（append-only 追加，2026-12-05）

| 判据 | 落点 | 反样本（真红） |
|---|---|---|
| ① 生命周期两端可见、缺收尾不许装完成 | `ui/src/app/render_on_demand_tests.rs::a_run_without_finish_stays_visibly_unfinished` + 正样本 `a_run_with_finish_shows_finished` | `RunFinished` 分支改成空 ⇒ **红** |
| ② 流式 delta 累加 == 正文 | `protocol/tests/unknown_event_tag.rs::streamed_deltas_accumulate_to_the_final_body` | 把 delta 当全量 ⇒ 只剩最后一段 |
| ③ **工具轨迹是可对账的行**（数据层） | `AgentEvent::tool_trail` + 同名测试：每次调用一行；**运行中 `ok=None`**；只有 End 无 Start **不得带工具名** | 运行中填 `Some(true)`（把"运行中"说成"成功"）⇒ **红** |
| 协议增量 | 7 变体**追加**（不插中间）· `PROTOCOL_VERSION=2` · anaphase vendored 副本同批（K18 绿） | — |

**③ 的 UI 面板仍未做**（具名缺口）：面板要新的可见面/字段 ⇒ 属 ②（需 owner）；本格只把**数据层**钉住，避免"看起来有轨迹"。

## 4.10 「视觉出口」第一层：静态页同构（面计数 0，2026-12-06）

**读数**：`snapshot --html` 输出**单文件静态页**（不启服务、不开端口、无 route）。它一直存在，但没有判据证明"页面上写的字 = 网格里画的字"。

**本轮补的判据**（`cli/tests/html_projection_matches_the_grid.rs`）：地址表说 `row R col C label L · id X` ⇒
① 页面第 R 行第 C 列起**真的是 L**；② 同一行里出现 X（agent 能指名）。只看页面自身，不需要第二套渲染。

**同时修掉两个真 off-by-one**（判据一写就抓到）：

| 现象 | 原因 |
|---|---|
| 地址表把每个节点指到**上一行**（`row 1 = p-html`，而那行是 status） | 网格第 1 行是 status，元素行从第 2 行起；原写 `i + 1` |
| 报的列落在 `{"text"…` 上 | 报的是"id 在正文里的位置"，而 id 在正文 JSON 里 ⇒ **不是不变量**；改为报**标签列**（可从 `grid.rs::rows()` 格式推出），id 作元数据 |

变异：行号退回 `i+1` ⇒ 红；列号偏一格 ⇒ 红。

**为什么这算 M-4 的第一层**：它证明"同一份投影可以有两种表达"，且 `面计数` 仍是 **0**（没有新监听面）。
真正的 WebUI（可交互、实时）仍需要面 0→1 与登记 —— 那一步等 owner。

## 4.11 M-4③ 登记草稿：可交互 WebUI（**面 0→1**，未开工）

> 本节只做**登记草案**：把"要开一个监听面"必须回答的四要素写清，并列出三条实现路径的**实测代价**。
> 不写日期、不写"通过"、不动代码。**开面属 ②，等 owner 一句话。**

### 4.11.1 现状读数（当轮实测）

| 项 | 读数 |
|---|---|
| Cellrix HTTP 监听面 | **0**（`surface-count`：`TcpListener::bind`/`axum::serve` 在非测试代码里 0 命中） |
| Cellrix 现有视觉出口 | **静态单文件页**（`snapshot --html`），已判：网格逐字一致 + 地址表可寻址 + 证轨（生命周期/工具）可见 |
| anaphase HTTP 面 | **19 路由**，`0.0.0.0:{cap_http_port}`，**全局鉴权中间件**：绑定人类之后除 `/v1/bind/*` 与 `/v1/health` 外**都要 Bearer**（`../anaphase-helix/src/main.rs:744-775`） |
| anaphase 静态文件能力 | 依赖里**无** `ServeDir`/`tower-http`/`rust-embed`（0 命中）⇒ 要发静态页需**新增依赖或内联字节** |

### 4.11.2 四要素（开面必答，逐条给候选）

| 要素 | 候选 / 现状 |
|---|---|
| **① 面本身** | 新监听端口（如 `127.0.0.1:50062`）· 或复用 anaphase 的 `50061` 加路由 · 或**不开面**（纯静态页 + 手动刷新） |
| **② 路由清单** | 最小：`GET /`（页面）+ `GET /events`（SSE 或轮询 JSON）。**每条都要登记**（面计数 0→1，路由数另计） |
| **③ 认证与绑定** | 三种：只绑 `127.0.0.1` 无鉴权（本机可用，跨机不可）· 复用 anaphase 的 Bearer 绑定（要共享 `bind_state`）· 一次性 token 写进 URL（最简单但会进日志） |
| **④ 退出条件** | 什么情况算"这个面不该存在了"。**占位符，不作声明**：`N` 次不同构 / `30` 天无使用方都**没有推导来源**，填入前必须先给依据（否则就是本文档反复纠的"无推导数字"） |

### 4.11.3 三条路径的代价（实测依据，不是估计）

| 路径 | 面计数 | 新增 | 代价 / 风险 | 我的判读 |
|---|---|---|---|---|
| **A · Cellrix 起 HTTP** | **0 → 1** | 一个 server（tokio+axum 或 hyper）+ 路由 + 静态资源内联 | 违反"Cellrix 只消费不拉起服务"的既有描述；要登记面与路由；要定认证 | 代价最高，**只在 owner 明确要"浏览器里点"时做** |
| **B · anaphase 加一条静态路由** | 19 → **20** | `ServeDir` 依赖或内联字节 + 一条 route | anaphase 已有鉴权中间件，**静态页会被 Bearer 挡住**（除非加进 open 列表，那就是改鉴权口径） | 中等；改鉴权口径属 ② |
| **C · 不开面（现状 + 增强静态页）** | **0**（不变） | 只是页面里加热刷新（`<meta http-equiv=refresh>`）或让调用方 `--watch` 重生成 | 无实时推送；交互（点击/确认）只能回到 CLI | **当前最合"勿增实体"**：观察够用，交互仍走 CLI/确认门 |

### 4.11.4 判据（无论选哪条，都必须能红）

1. **同构**：页面上的字 == 网格/事件派生出的字（① 已建立，可复用）。
2. **可寻址**：页面报到 `row/col/label` 的位置真的写着该标签（① 已建立）。
3. **不假绿**：页面缺数据时必须显示"未收尾/不可达"，不得显示成正常（② 已建立）。
4. **新面必登记**：若开面，`surface-count` 的期望值必须同步更新（否则 `surface-count` 红）——**这条本身就是"开面不许悄悄开"的判据**。

### 4.11.5 结论

**我不建议现在开面。** 理由三条：① 观察需求已由 ①② 满足；② 交互需求（确认/拒绝/取消）今天走 CLI 与确认门，没有"必须在浏览器里点"的实例；③ 开面会同时触发"面计数变更 + 认证口径 + 退出条件"三件事，而它们目前**没有真实使用方**。

⇒ 等到**触发条件**出现，再按 A/B/C 中的一条登记。

**触发条件（2026-12-06 更正）**：异步审批的**场景已登记**在 `docs/PLAN.md:138`（S1 异步审批：鉴权 / 有效期 / 手机或社交账号批复 / 事后入事件流）。
**"场景已登记，触发未到"** —— 不是"没有真实使用方"：使用方（手机上批复的人）已经具名，缺的是**"必须在浏览器里点"的实例**与开面的前置（P1 八场景 · 面计数登记规则）。
（原句写"第 5 节 S1"，两处都指错：本节第 5 节是「不做清单」；而 `S1` 是本文件**已闭**的「未知事件 tag」格。编号撞车，已按 `docs/PLAN.md:138` 改写。）
## 4.12 自答三问（2026-12-06，按 YB 留的开放位；答案由我给，但每条都要能复核）

### ① 这次改准会不会新增第二份事实 / 新判据 / 新待裁项？

**会新增一条判据，必须具名**：`gate_inventory_check` 里加了「CI 里 surface-count 不许带 `--expect`」的检查。
理由：`--expect` 能把"面计数变了却没同步"这条机械约束**从命令行绕开**（实测：注入一行 `TcpListener::bind` ⇒ 默认命令 rc=1；同一命令加 `--expect 5,19,4,1` ⇒ **rc=0**）。
⇒ 按 `VISION:458` 把它记为**正确性修复类豁免**（修的是"判据可被调用方调松"），**不是新增路线格**；**不新增文件、不新增面**。

### ② 「判据 4 能红」该写进正文还是只具名边界？

**两句都写，且分开写**（`§4.11.4` 已按此改）：

| 句 | 范围 |
|---|---|
| **忘同步 ⇒ 红** | 机械约束（默认调用下实测成立） |
| **同步了、但没走四要素登记与 ② ⇒ 不红** | **治理边界**（判据自动响不了） |

⇒ 「开面不许悄悄开」这句**不能当口号用**：它前半是判据、后半是授权，合成一句就会让人以为门已经守住了。

### ③ 收口表里还有没有「未闭写成闭 / 已闭写成待落地」？

我扫了一遍本文件的状态行，**只有 M-2 一处**，已按"真生产 vs 夹具"写准（`§4.8`）。
其余状态行的对账结果：

| 行 | 状态写的是 | 现量 | 一致 |
|---|---|---|---|
| `§4.8` M-1 | **已实现 v2 七变体**（面板/Envelope 未做） | 7 变体已落、`PROTOCOL_VERSION=2`、K18 绿 | ✅ |
| `§4.9` M-1 ①②③ | 三条判据 + 反样本 | 三条测试在仓 | ✅ |
| `§4.10` 视觉出口①② | 已判（面 0） | 两条测试在仓 | ✅ |
| `§4.11` M-4③ | **登记草稿，未开工** | 面计数 0、无可交互 WebUI | ✅ |
| `:81` M-4 行 | 「owner 已表态；登记未完成前不动」 | 与 `§4.11` 结论一致 | ✅ |

### ④ 剩下一格判据自动响不了的（具名，不装门）

> **「同步了期望值、也走完四要素登记，但没经 ② 授权就开面」** —— 这一格**没有可自动红的判据**。

按 `VISION:489`（层归属是设计判断，不可推导）与 `:497`（真值由持有人持续确认）：这是**设计判断**，判据自动响不了 ⇒ **标为治理边界**，不写成"已守住"，也不为它新立一条只能靠人签的门。

## 5. 不做清单

手绘聊天面板 · 行段/单元格级脏粒度 · TUI 假装富文本/图片 · 布局写进渲染代码 · 复刻 DSH 像素 ·
把"能判定"的东西搬进界面 · **为未来需求提前实现功能**（只留槽位）。

## 6. 纪律（可 grep、可判）

| # | 纪律 | 判读方式 |
|---|---|---|
| R1 | **时间轴三类分列**：① 周期 timer（`interval` / `poll_secs`）**越界**；② 输入采集 `poll(50ms)`+`sleep(10ms)`（`ui/src/app/dispatcher.rs:34-42`）**域外**；③ **请求级 deadline** `timeout(DEFAULT_TIMEOUT_MS)`（`transport/src/stdio.rs:148-160`）**不算越界，但也不许写成"零时间"** | grep `ui/src/app.rs` / `AppState` 内 `interval|poll_secs` = 0 |
| R2 | **自测 ≠ 成立**：判据自测绿只证明"会红"；只有真比对证明被检物一致；不可量必须具名（`rc=4`/notice） | 工具输出里口径与数字同列 |
| R3 | **证据域分级**：L1 一手外部文档 / L2 仓内坐标（读代码） / L3 旧快照 / **L4 映射假设**。**L1、L3 不得当成"已有落点"** | 每条结论带域标签 |
| R4 | **不得写成"已验"**：`--strict rc=1` 内的一切 · 双报告未齐项 · 件辛格 2/3/4 · `focus_user_set` 三案 | 这些是既存红，不销不派生 |

## 7. 风险与退路

| 风险 | 退路 |
|---|---|
| 扩 `AgentEvent` 触发版本不兼容 | S1 三条判据 + `PROTOCOL_VERSION` 门；老客户端**明说不认识** |
| `untagged` 试序误分类 | S2：来源进信封，与类型分开编码 |
| 布局契约动到既有 8 条确定性测试 | 契约与现三槽**并行**，绿后再切默认 |
| 局部渲染计数受调度影响 | 只收**逐步累积序列** |
| WebUI 面 0→1 | 动手前写登记项（面、路由、认证、退出条件） |
| anaphase 三槽改动面大 | 先出补丁草稿 + 三列读数，owner 一句再动 |

## 8. 开放问题（待 owner）

1. P0 四格是否就是"先留槽位"的全部？
2. M-1 的协议增量（扩枚举 + 版本门）是否批准？
3. S3/S4 现在做，还是等前额叶范围定了一起做？
4. 前额叶范围收窄为三条（常驻在线 / 工作记忆缓冲 / 唤醒调度；JP-1 已覆盖"复杂度"）——同意否？
5. **消息可达的语义边界是什么？传输手段待裁、只登记不选定。**（原稿"是否用长轮询"已作废：那是把手段写进了需求）

---

# 附录 A · CI-144 持帧预案（结论，非验收）

## A.1 一句话

**省掉的不是某个字段，是整层"第三方可达性平面"**：全局设备 token 注册表 · 系统级常驻单连接 · 按电量/性能调度唤醒 · 离线暂存与合并 · 全局配额与回执。CI-144 只保留**协议自己持帧**。
**好处可确定地省**（概念数、常驻面、身份背书链路、跨进程协调）；**代价一格没消失，全部换落点**（会话生命周期 / 编排层持久化 / 生产者常驻 / 重连去重 / 身份背书 / 离线可达 / 系统调度 / 验收数）。

## A.2 **"有回复"≠"已送达"**（本轮最硬的结论）

| 层 | CI-144 现状 | 坐标 |
|---|---|---|
| **L1 应用级回执** | **有**：请求 → 对端解码 → 执行 → `write_all`+`flush` → 回 `ActionResponse`（`Success`/`Failure`/`Pending`） | `transport/src/stdio.rs:140-162` · `../anaphase-helix/src/ci144/server.rs:122-136` · `protocol/src/action.rs:16-20` |
| **L2 传输 ACK** | **无**（精确检索 `\bACK\b` = 0；`receipt` 唯一命中是复制回执照） | — |
| **L3 渲染/人见回执** | **无**（三变体里没有 `rendered`/`seen`/`delivered`） | — |

⇒ 能确认"经手人干过活"，确认不了"东西到了眼前"。**要 L2/L3，只有两条路**：`ActionResponse` 加 `rendered/seen`（动协议正文 + `PROTOCOL_VERSION`）**或**流外代持（P1 Outbox / signoff 扩展）。两者都是"把省掉的层请回一小块"。

## A.3 三枚"章"各能证明什么

| 章 | 谁盖 | 证明 | 不证明 |
|---|---|---|---|
| `ActionResponse` | 子进程 | 解码+执行+flush | 帧没丢 / 人看到 / 跨重启 |
| `ActionRequest.view_hash` | 发件人 | 请求对应"你看到的那页"（`protocol/src/action.rs:9-10` 注释 CIC13） | 对方收到 |
| `x-tuck-trace` | 网关 | 审计链/正文/ledger 同一 join key | 已送达 |

`x-tuck-trace` 是**活代码**：注入 `../anaphase-helix/src/adapters/http_reasoning.rs:113` · 消费 `Tuck/crates/tuck-gateway/src/gov.rs:98` · 反样本见 `../helix-mind/docs/helixECO/ECOSYSTEM.md:386`（不带头 ⇒ `trace_id="local"`）。
（注：`Tuck/crates/tuck-core/src/proxy.rs:49` 的 `TRACE_HEADER = "x-tuck-trace-id"` **名字差一截**，不是同一个头的消费点。）

## A.4 为什么"章回不到发件人手里"

回执与事件**同走一条 stdout**，用 `#[serde(untagged)]`「先试 Event、再试 Response」分辨（`transport/src/stdio.rs:21-29`）⇒ **发件人同时是拆信人，没有第二双眼睛**。Apple 之所以需要一层中间平面，不只是为了送出，也是为了设备侧反馈能经**独立通道**回到 provider。

## A.5 触发条件（什么时候才动这把锤子）

- **P1 进程轴**（`docs/VISION.md:443-448`：守护进程 + attach/detach + 广播；前置=多写入者串行化、Outbox 收敛"事件已记/效果未做"；起步仅本地 unix socket，认证推迟 P4+）落地；**或**
- 出现**真实第三方使用方**要求 L2/L3；**或**
- owner 明确下令。
在此之前：**不新增协议正文、不新增枚举、不新增面、不新增待裁项**（`VISION:458`「路线图只减不增」）。

## A.6 身份背书现状（避免绝对化表述）

- Cellrix 内**无签名实现**；`CapabilityManifest` 是**自报身份**（`agent_name`）。
- **跨仓**：`Tuck/crates/tuck-audit/src/lib.rs` 有 `open_with_anchor`（feature `anchor`）与 `ed25519` 模块（RFC 8032 确定性签名）⇒ **审计链批锚定 = 事后完整性，不顶投递时身份背书**。
- ⇒ 结论不变：**无第三方身份背书**；但"全仓无签名实现"这种绝对说法不成立，须带仓名与作用域。

## A.7 本附录的证据边界

- 以上为**直连正本逐字静态读**（L2），**不是跑出来的读数**；"能红"只给形状，不升级为"已验"。
- 未跑 `cargo`、未起 PTY、未写仓、未产交付文件。
- 矩阵与"巨人对照"属 L1→L4 的**推理**，不进判据；外部专有名号只在类比里出现，**不进正文判据**。

---

# 附录 B · 未立项意图（owner 2026-12-04，只记录）

## B.1 社交渠道适配器 / Helix-Executor
要：专属社交账号 · 凭证托管 · 与 owner 在手机上对话 · HITL 远程确认 · 极小额度受控 token 赚取。
不要：自主交易 / 大额 / 未确认对外支付 / 明文 cookie / 定稿前新增面。
读数：Tentacle 是**按需执行**（无常驻监听）⇒ 只有"发/读"能做成插件；Tuck 有凭证原语（对象是 LLM key）；HITL 现在是**单一注入回调**（`../anaphase-helix/src/hitl.rs:184`），**无队列/投递层**；CAPABILITY-13 在仓内是**协议族名**，不是队列实现。

## B.2 前额叶 / 右脑（生存模式调度）
要：判"要不要理" · 决定何时调左脑 · 工作记忆缓冲 · 仅生存模式。
读数：**JP-1 已实现且已接线**（`../anaphase-helix/src/run_cycle/mod.rs:1084` → `memory.set_complexity`），**已有小 LLM 后端（opt-in，失败回退规则）**（`../anaphase-helix/src/judge.rs:1-11,141,148`）；生存模式存在（`../anaphase-helix/src/config.rs:14`）。
⇒ 真正新增的是三条：**常驻在线**（语义：会话不因一次交互结束而丢，**不是**"持连接/起轮询"）· **工作记忆缓冲** · **唤醒调度**。

## B.3 参考
`@Jasonmilk/临时资料存放/Helix-Mind时刻Online_草案.html`（右脑主体完整方案；三条命题摘录：「在」先于「对」· 主体在"会翻页"的连续性上 · 不急才准离场）。正文不复制进仓。

---

*预案 v2 · 2026-12-04 · 七行草案改动已并入；附录 A/B 为结论与意图存档，防止知识腐烂。*

---

# 附录 C · 判据索引（**指针级**，2026-12-05）

> **这是什么**：一张**门牌号索引** —— "哪一格由哪条判据守着、反样本叫什么"。
> **这不是什么**：不是判据正文、不是期望读数、不进 rc、不进门清单、不计面计数。
> 为什么这么限定：任何"把判据内容再抄一遍"的索引都会随测试漂移，成为 `VISION:196` 禁的第二份事实
> （即"刚否掉的 writers.json 换皮"；**writers.json 不是文件**——那是曾拟名的索引，已否决）。**索引只写坐标，读数为准看测试本身。**
>
> **谁读它**：接手者/下一个 agent 在**要加新门之前**先查"是不是已有";以及 `HANDOFF` 的指针块（已挂）。
> 若哪天没人读 ⇒ 它就是第二个 ports.json（**不是文件**：被否决的"每端口一文件"形态），应当删掉而不是留着。

| 格 | 判据（测试/工具名） | 位置 | 反样本（变异） |
|---|---|---|---|
| S1 ① | `an_unknown_event_tag_is_a_named_error_not_a_silent_skip` | `protocol/tests/unknown_event_tag.rs` | 加 `#[serde(other)]` ⇒ 红 |
| S1 ②③ | `an_unknown_tag_ends_the_stream_and_wakes_a_pending_request` | `transport/tests/unknown_event_stops_the_stream.rs` | `break→continue` ⇒ 红；只发一条 channel ⇒ 红 |
| S2 | `the_same_events_from_two_sources_paint_identically` | `ui/src/app/render_on_demand_tests.rs` | first-wins ⇒ 红 |
| M-5 | `the_grid_can_be_judged_without_any_terminal` | `cli/tests/headless_reconciliation.rs` | 两画家分叉 ⇒ 红 |
| S6/M-2 | `five_regions_come_from_data_and_the_engine_is_untouched` | `layout/tests/regions_are_data.rs` | `slots.truncate(3)` ⇒ 红 |
| M-1 ① | `a_run_without_finish_stays_visibly_unfinished` | `ui/src/app/render_on_demand_tests.rs` | 收尾分支置空 ⇒ 红 |
| M-1 ①（正） | `a_run_with_finish_shows_finished` | 同上 | — |
| M-1 ② | `streamed_deltas_accumulate_to_the_final_body` | `protocol/tests/unknown_event_tag.rs` | delta 当全量 ⇒ 红 |
| M-1 ③ | `tool_calls_become_rows_that_can_be_reconciled` | 同上 | 运行中填 `Some(true)` ⇒ 红 |
| M-3 | `only_the_changed_node_is_repainted_and_the_result_is_identical` | `ui/src/renderer.rs`（内联） | 恒脏 ⇒ 红；不拷单元格 ⇒ 红 |
| M-3（集成） | `a_single_node_change_repaints_one_node_and_nothing_else` | `ui/src/app/render_on_demand_tests.rs` | — |
| 模式行 e2e | `two_tab_presses_write_two_rows_with_the_injected_period` · `without_a_period_the_run_refuses_by_name` | `cli/tests/mode_stream_e2e.rs` | period 写死 ⇒ 红；守卫换默认值 ⇒ 红 |
| 模式行 seq | `seq_is_max_plus_one_over_mode_rows_only` | `protocol/src/mode_event.rs` | 混入 intent 行 ⇒ 断言失败 |
| 模式行（UI） | `mode_rows_are_written_only_with_an_injected_sink_and_real_period` | `ui/src/app/render_on_demand_tests.rs` | — |
| 空转断言 | `no_vacuous_assertions_in_the_repository` | `cli/tests/no_vacuous_assertions.rs` | 塞 `assert!(true)` ⇒ 红 |
| 字节切片 | `no_byte_slices_on_text_in_production_code` | `cli/tests/no_byte_slices_on_text.rs` | 塞 `t[..4]` ⇒ 红 |
| 绘制层时钟 | `nobody_in_the_paint_layer_reads_the_clock_on_its_own` | `ui/tests/painters_do_not_read_the_clock.rs` | 塞 `SystemTime::now()` ⇒ 红 |
| 面计数口径 | `--selftest` | `tools/surface-count.js` | 期望值改错 ⇒ 红 |
| 版本矩阵 | `--selftest` | `tools/version_matrix_check.js` | 改一位 sha ⇒ 红 |
| ADR 锚定 + 正则 | 内置 20 条 check | `tools/adr_anchor.js` | 去左边界 ⇒ 红 |
| 跨仓端口 | `--selftest` + 组件落地 | `../helix-mind/tools/canon-drift.py` | 删 `planned` ⇒ 红 |
| 灰态（日志） | `unconfigured_and_empty_are_not_the_same_line` | `../anaphase-helix/src/run_cycle/memory_retrieval/memory_status_tests.rs` | 没配渲染成 `reachable` ⇒ 红 |

**维护规则**：加/删判据时**只改本表坐标**；不要把期望值、断言正文抄进来（那会让表变成第二份事实）。

---

# 附录 D · CI 环境能跑什么（2026-12-06 只读盘点）

> 用途：CI 是**单仓、无活链、无兄弟仓**的。哪些测试在那里会真跑、哪些只是声明"缺输入"，必须一眼可查 ——
> 否则"CI 绿"会被读成"活链也验过了"。

**总数（当轮实测）**：integration 目标 **25** 个 = 可跑 **23** + 依赖活链/兄弟仓 **2**。
可跑的 23 个里有 **5** 个需要 pty（CI 提供 `forkpty`，本地也一样跑）。

| 类 | 目标 | 在 CI 里的行为 |
|---|---|---|
| **纯离线**（18 个） | 其余 integration 目标 + 各 crate 的 lib 测试 | **必跑必绿** |
| **需真 TTY**（5 个） | `transport::p3_bridge_pty` · `p3_pty_contracts` · `p3_real_tui` · `cli::tui_smoke` · `cli::mode_stream_e2e` | **必跑必绿**（CI 有 pty） |
| **需活链 / 兄弟仓**（2 个） | `transport::ci144_anaphase_live`（`#[ignore]`）· `transport::anaphase_live`（缺 `anaphase-helix/ecosystem/chain.json` ⇒ `NEEDS-INPUT` 后通过） | **不判红**，但**显式声明缺输入** |

**具名已知（不是"已守住"）**：`anaphase_live` 在 CI 里"绿"只表示**它没有输入**，不表示链路通过；
设 `ANAPHASE_REQUIRED=1` 会让它**真红**——这是给 ring-check 用的，CI 不设。


## 4.13 读数：`status` **不进 grid**（2026-12-06，四区定稿）

**起因**：五区里的 `status`（1 行）我试着放节点进去，真 pty 读数：

```
行27: ┌Status──────────────────────────────────────────────────────────────
行28:  ^C Exit  │ Tab Focus  │ …（app 自己的状态栏）
```

⇒ **1 行高 + 有边框的 widget 只能画出上边框**，内容不可见，还比不留更丑。

**根因**：**状态栏本来就存在**，而且不是 grid 的一部分 —— `ui/src/renderer.rs:117`
`layout_height = terminal_height - 1 - cockpit_h`：那一行由 app 直接画（`[run:]` / `[tool:]` / `[confirm:]` 都在上面）。

⇒ 在 grid 里再声明一个 `status` 区 = **同一条状态线画两次**（一物二名）。

**决议**：**四区 + app 状态栏**：
| 区 | 来源 |
|---|---|
| `sidebar` / `conversation` / `trajectory` / `chat` | agent 声明的 grid（**真生效**，见 §4.14） |
| 状态行 | **app 直接画的那一行**（不进 grid，不参与表达式） |

两个生产者（`mock-agent`、`anaphase make_manifest`）同步去掉 `status` 行；anaphase 的判据
`the_manifest_declares_five_regions` 改名后的期望值改为四区（`sidebar, conversation, trajectory, chat`）。

**反样本**：把 `status` 行加回 grid ⇒ 判据红（区域名与声明不符）。

## 4.14 更正：声明过的 grid 曾**根本没到达引擎**（2026-12-06）

| 路径 | 缺陷 |
|---|---|
| `cli` 离屏 `snapshot` | 硬写 `manifest: None` |
| TUI `renderer.render(f, snap, None, …)` | manifest 在作用域里却没用 |

⇒ 上一轮"五区可见"的读数是**隐式三槽**，不是声明式布局 —— **「像」被当成了「是」**。

修好后 pty 读数：侧栏 25%（声明值）· **Trajectory 带出现**（`c1 calc ended`）· chat 带 · 状态行由 app 提供。
判据：`cli/tests/declared_grid_reaches_the_renderer.rs`（离屏；要求声明区名出现、隐式 `main`/`bottom` 不出现）；任一处改回 `None` ⇒ 红。

## 附录 D · 节点出现条件（`when`）契约（2026-12-09 · append-only）

**约定位置**：`node.content.when` —— 不新增线上字段，因为动 `NodeWire` 会牵出版本矩阵、
双侧一致性与 agui conformance；`content` 本来就是自由数据。等它被证明需要类型化再升格（胶体 → 晶体）。

**形状**：
```json
{"when": {"field": "skipped", "op": ">", "value": 0}}
```

**语义（逐条可判）**：
1. **缺省 = 永远显示**（任何现有节点不写 `when` ⇒ 行为不变）；
2. 求值对象是**快照自己的 `metrics`**（不是外部状态）⇒ 条件可复现；
3. 条件**不成立** ⇒ 节点不参与布局，并在 `LayoutOutput.hidden_nodes` **逐个记名**；
4. 状态栏以 `[nodes:hidden N]` 报数；`N == 0` ⇒ 不出现（不画空标记）。

**两处保守方向是刻意非对称的**：
- 条件引用的字段**不存在** ⇒ **不显示**（快照不完整时宁可不画"无法证明"的东西）；
- 算子**拼错**（未知 `op`）⇒ **仍显示**（拼错不该悄悄删内容）。

**判据（已落地）**：
- `layout/tests/a_condition_hides_and_is_counted.rs`：条件假 ⇒ 不布局且被记名；条件真 ⇒ 布局且计数为 0；
- `ui/src/app/render_on_demand_tests.rs::a_condition_hidden_node_is_reported_in_the_status_bar`：
  报数必须**真的上屏**（把标记改静默 ⇒ 红，已用变异验过）。

**为什么"隐藏必须计数"**：隐藏而不计数 = 静默丢弃；计数而不显示 = 没统计。
同族缺陷本周出现三次（`skipped` 不上屏 · 节点消失不计数 · 条件隐藏不计数）。

**尚未有真实使用者**：给哪个面板加 `when` 需要事实（如"待确认数"）或 UX 裁决（如"全绿时收起生态面板"），
二者都属 ②；在此之前本契约只有判据、没有使用者——**"有门没上工"要写在明处**。

## 附录 E · 本轮代码反哺文档（2026-12-09/10 · append-only）

代码先走，文档补记。**每条都能在代码里指回判据**。

| # | 能力 | 代码 | 判据 |
|---|---|---|---|
| E1 | 过程带收成**一行标签**（不再按阈值折叠） | `anaphase ci144/band.rs` | 名字+顺序+状态逐项一致；阈值删除因"容量结构上就是 4" |
| E2 | 节点出现条件 `when`（`content.when`） | `layout/src/conditions.rs` | 假 ⇒ 不布局且进 `hidden_nodes`；字段缺失 ⇒ 不显示；算子拼错 ⇒ 仍显示 |
| E3 | 隐藏必须报数 | `app::hidden_marker` → 状态栏 `[nodes:hidden N]` | 绘制路径 + 真终端，两处都会红 |
| E4 | 变化必须报数 | `app::node_diff` / `diff_marker` → `[nodes:+a -b]` | 只消失也要报（单向判据会漏删除） |
| E5 | 声明的动作必须有人接 | `anaphase tests/declared_actions_have_handlers.rs` | 死按钮 `confirm_intent` 已删；再加未处理动作 ⇒ 红 |
| E6 | 产出的 metric 必须有人读或具名 | `anaphase tests/metrics_are_read_or_named.rs` | 两向：未读未登记 ⇒ 红；已读仍登记 ⇒ 红 |
| E7 | `when` 的第一个真实使用者 | `ecosystem` 节点按 `ecosystem_down > 0` | 全绿时真链上**看不到**生态面板，但计数可见 |
| E8 | 状态树画成树 | `widgets/state_tree.rs::render_tree` | 有 `branches` ⇒ 树形前缀且**无裸 JSON**；其它形状退回 JSON（不猜结构） |
| E9 | slice 行显示 `skipped` / `REJECTED` | `cli/src/main.rs::slice_period_node` | 真终端字节流里必须出现 |
| E10 | 真链可用 | `live-agent` 转发 projection + manifest | 真链判别式（`├─`、无裸键名）+ `[nodes:hidden N]`；不可达 ⇒ 具名 SKIP |

**尚欠（具名，不假装）**：
- **流式增量装配**（A2UI 式的块级追加）：0；
- **虚拟列表/懒加载**（长会话只渲染可视区）：0；
- `metrics` 里仍有 4 个键登记为"没人读"（各带理由），等 `when` 的后续使用者。

## 附录 F · 块增量已落地，但**流式文本还没走它**（2026-12-10）

**已落地**（`ui/src/widgets/blocks.rs` + `renderer`）：
- `content.blocks` 形状，与 `TagStrip` 同族；
- `first_changed_block` 纯函数 → 渲染器只画新增块；
- 判据两向：追加一块 ⇒ `blocks_repainted == 1`；改第一块 ⇒ 全部重画（变异验过会红）。

**具名缺口**：**流式对话文本走的不是快照节点这条路**：

```
AgentEvent::TextMessageContent { delta } → append_stream_delta → state.chat_history
                                        → 对话面板 widget（整块重画）
```

⇒ 也就是说：**`blocks` 现在只优化"快照里的面板"，没有优化"正在流式增长的对话"**。
**这正是 DSH 那套最看重的一半**（长回答逐段出现），所以不能把它算作"流式增量装配已完成"。

**下一步（要动的是对话面板，不是协议）**：
1. 对话面板把 `chat_history` 的每条消息当作**块**喂给同一套 `first_changed_block`；
2. 判据两向：追加一个 delta ⇒ 只重画尾部一行；**改前面的消息 ⇒ 全部重画**（防"只画尾巴"吞掉编辑）；
3. 计数器复用 `blocks_repainted`，**不新增第二个计数器**（事实单源）。

### F.1 对话面板的**块语义**（2026-12-10 定义，接事件前先定）

| 问题 | 裁定 |
|---|---|
| 对话面板的块 = 什么？ | **一条消息**（不是一帧、不是一个 delta） |
| 追加一个 delta 时发生了什么？ | **最后一条消息这个块内部变了** ⇒ `first_changed_block` 返回**最后一条消息的下标** |
| 因此"增量"意味着什么？ | **只重画最后一条消息当前的可见行**——不是"只重画新增的那一个字符" |
| 判据怎么写？ | 追加 delta ⇒ `blocks_repainted` **不超过最后一条消息的行数**（不是 ==1） |

**为什么不用 delta 当块**：delta 不是可渲染单位（它可能切开一行、切开一个 UTF-8 字符）；
块必须是**能独立画出来的东西**，否则"只画新增"必然撕裂。

### F.2 滚动 + 增量的两向判据（防静默残影）

- **正向**：滚动到中部 → 追加 delta → **滚回底部** ⇒ 屏幕与"从未滚动过的同一状态"**逐字符一致**；
- **反向**：故意用**错的行偏移**做复制 ⇒ **残影复现 ⇒ 红**（没有这条，"滚动 + 增量复制"的失败模式不会被发现）。

## 附录 G · 回复身份（`reply_id`）—— 动事件面之前先定三样（2026-12-10）

**为什么必须先做**：同一个回复有两个来源（事件流的草稿 + 动作响应的定稿）。
渲染层靠"文本相同"去重，等于**在消费端打补丁**；而"同一回复有两个来源"本身就是**第二事实源**。
不先修事实层，后面每层都要带"消息可能重复"的补丁：消息几何、滚动判据、增量复制。

### G.1 语义：**一个回复一个 id**（不是"一次交互一个 id"）

- 回复是**事实**，交互是**过程**；要去的是"同一事实被画两遍"，不是"同一过程被记录两次"。
- 携带方：**流式结束事件**（`TextMessageEnd.message_id`，已存在）与**动作响应的定稿**（**待加字段**）。
- 已知缺口：`ActionResponse::Success { message }` 目前**没有 id** ⇒ 只能按文本或位置猜。

### G.2 合并规则：**流是草稿、响应是定稿；同 id ⇒ 定稿覆盖草稿**

| 到达顺序 | 规则 |
|---|---|
| 先流后响应（同 id） | **覆盖**同一记录（不新增） |
| 先响应后流（同 id） | 流**不新增**记录；若定稿已在，草稿丢弃 |
| id 不同 | **视为两条**（并**计数**：`reply_id_mismatch`，这是缺陷信号，不是正常路径） |

**不采用"截断流"**：流可能比定稿多出行（思考段落），截断会丢内容；**覆盖**只保留一份正文，而完整轨迹仍在过程带。

### G.3 两向判据

- **正向**：同 id ⇒ 历史里**恰好一条**；把渲染层的 `dedup_by`（`input_box.rs`）**删掉后仍不重复**。
- **反向**：构造"两边都发但 **id 不同**" ⇒ **重复必须复现 ⇒ 红**。
  （这条证明"去重靠 id，不靠文本相同"；没有它，把 id 换成随机值也照样绿。）

### G.4 落地顺序（三处，缺一不可）

1. `protocol`：`ActionResponse::Success` 增 `reply_id`（可选字段，旧对端忽略）；
2. `anaphase`：动作响应用**本轮 `message_id`** 填充；
3. `Cellrix`：历史按 id 合并，**删除**文本去重，新增 `reply_id_mismatch` 计数（0 ⇒ 不显示）。

## 附录 H · 附录 G 的前提被推翻：**"两个来源"只在夹具里**（2026-12-10）

动手前按"先查前提再估算连锁面"做了两项检查，结果推翻了 G 的前提：

| 检查 | 读数 |
|---|---|
| `TextMessageEnd` / `TextMessageContent` 由谁发 | **anaphase 从不发**（`src/` 里只有协议类型定义，无 emit）；`live-agent` 也**故意不发**（注释：delta 是推理计划，不是答案）|
| 谁会发 | **只有 `mock-agent`**（夹具）：`E::TextMessageContent { message_id: "m1" }` + `TextMessageEnd` |
| 动作响应能否拿到 `message_id` | **拿不到**（该值只在夹具里硬编码，真实链没有这个流） |

### H.1 结论

> **"同一回复有两个来源"是夹具路径的产物，不是真实链的事实。**
> ⇒ 为它做**协议迁移**（新 `reply_id` 字段 / 两通道共享 id）是**为一个不存在于真链的问题付迁移成本**。

### H.2 处置（G 卡降级，不撤销）

- **不新增 `reply_id`**；
- **不共享 `message_id`**（真实链没有它）；
- 保留的**真问题**只有两个，且都很小：
  1. **夹具自证**：`mock-agent` 同时发事件流与动作响应 ⇒ 它演示的是"重复"，而我们据此以为产品有缺陷。
     修法：夹具二选一（要么发事件流，要么发响应），并在夹具里写明它演示的是哪条路径。
  2. **真链没有真流式**：anaphase 的 delta 是**推理计划**，答案只在收尾帧 ⇒ `live-agent` 只能把定稿**切块后发**来模拟打字感。
     **这是真的缺口**（DSH 的"逐字出现"在真链不存在），但它的修法不在协议，而在**上游产生答案的流**。

### H.3 判据（替代 G.3）

- **夹具判据**：夹具**不得**同时发事件流与动作响应；若同时发 ⇒ 红（否则"重复"永远是自己造的）。
- **真链判据**：真链里**不得出现** `mock` 才有的 `message_id`（`"m1"`）；出现 ⇒ 说明又跑在夹具上（与 `[src:live]` 同族）。

### H.4 两条已确认的前提（2026-12-10）

**① `Failure{recoverable}` 在消费者侧的含义**（已实现，判据 `ui/tests/failure_status_two_way.rs`）：
- 流已产出正文 + `recoverable` ⇒ **不显示红叉**，状态行写 `[chat:stream] 答案由事件流提供`；
- 否则照旧报错。**两向**：不可恢复 ⇒ 必报错；没有任何流产出 ⇒ 必报错。

**② `chat_history` 是**只追加**的**（P1 收尾的前提，已 grep 确认：只有 `last_mut` 与 `push`；
唯一的 `pop` 在 `security_notification`，属另一个 Vec）⇒ **`msg_index` 稳定**，可以做 `Vec<(msg_index, rect)>`。
**具名局限**（已写在 `writers.rs`）：流式增量靠"最后一条"定位，**工具事件插入会打断**；有真实交错再补标识。

### H.5 真链真流式：**有意延迟**（不是待办）

- **决策**：暂不做（要重划"推理计划流"与"答案流"，属上下文分层，②）；
- **日落**：**P1 收尾完成时**（= 对话面板每消息几何 + 只重画最后一条 落地后）回来重新评估；
- **为什么要日落**：不设日落它会变成"永远在做但永远做不完"的僵尸项。

## 附录 I · 对话面板"每消息几何"的规格（2026-12-10 · 三点已定死）

**背景**：`ui/src/widgets/input_box.rs` 的"消息→行"装配同时承载三件事——
翻页/滚动（`:66-86`）· 相邻同文去重（`:97-99`）· 换行与等宽缩进（`:131`）。
所以几何不能是旁挂的 `Vec`，它必须**先成为这三件事的共同坐标**。

### I.1 `msg_index` 的语义（**去重后**）

- `message_geometry(msgs, width)` 里的 `msgs` 是**去重之后**的可见序列，
  `usize` 是**去重后的稳定序号**（只追加，不重排）；
- **去重前后的映射不进 `message_geometry`**：需要时由调用方维护，避免一个函数两种身份；
- 「最后一条消息」= **去重后序列的末项**（与增量重画的定位一致）。

### I.2 等价性判据：**验分界，不只验总数**

- ❌ 只验「各消息 rows 之和 == 装配后总行数」——**总数对、分界错**会漏过；
- ✅ 加一条：**每消息的 `start_row` 必须与装配后的实际起始行逐项一致**。

### I.3 滚动判据的比较范围：**整个可见帧**

- 比较对象 = **滚回底部后的整帧内容**（不是只比底部几行）；
- 理由：只比底部 ⇒ **中部残影**永远抓不到，而"错偏移"最先污染的就是中部；
- **反向**：把 `start_row` 故意 `+1` ⇒ 残影必现 ⇒ 红（这条证明判据真的能红）。

### I.4 装配顺序（必须与现状逐字一致，否则先红）

```
dedup → tail 取窗 → 前缀/缩进 → 按 width 换行 → 累加 rows
```

### I.5 对账口**第一次开火**（2026-12-10 · 真链读数）

用夹具发一条 400 字的长消息（`MOCK_LONG=1`），开 `CELLRIX_DEBUG_CHAT=1`：

```
[chat] 行数对不上：装配 8 行 · msg_geometry 参照物 6 行
```

**这不是 bug，是参照物窄了**——它证明两件事：

1. **判据真的能红**（短消息时它沉默，长消息时它说话）⇒ 这个仪表可用；
2. **参照物的宽度模型不对**：装配把**前缀**（`Helix 07:12␣␣` / `你 07:12␣␣`，两者宽度不同）
   算进同一行再折行，而参照物用了**整条宽度**；另外装配里还含**输入行**，参照物不含。

### I.6 修正方向（下一步，不是本轮）

- `rows_of(text, width)` 要收 **per-message 的可用宽度** = `width - prefix_width(who)`；
- 对比范围要**排除输入行**（`lines.len() - 1`）；
- 修完重跑同一条长消息 ⇒ 期望告警消失；再故意把 prefix 宽度 +1 ⇒ **应重新报警**（反向）。

## 附录 J · 布局评审与"问了几个问题后断开"（2026-12-10）

### J.1 "4 个问题后断开"：**未复现**，但读数已具名

用真链 + pty 连发 4 条消息（每条间隔 22s，共 180s 观察）：

```
sent q1..q4 · **180s 存活** · 无 [cellrix]/[stdio]/panicked 日志
```

⇒ 在我这套仪器下**不复现**。可能差异：你是**连续快速**发（不等回复）、或中途触发了工具调用、
或回复很长导致阻塞。**现在终端会留下具体原因**（`[stdio] agent 读循环结束：…` / `[cellrix] 退出原因：…`），
下一次请把那行贴我——比猜有用。

### J.2 布局评审（对照常见聊天客户端）

**大厂/主流客户端的稳定习惯**（Codex / DSH / 各家 IDE 内嵌 chat 共通）：

| 位置 | 惯例 | 为什么 |
|---|---|---|
| 左 | 会话列表 / 上下文缩略 | 稳定不抢焦点，可折叠 |
| 中 | **对话正文（最大、唯一滚动区）** | 用户的注意力 80% 在这里 |
| **中下** | **输入框（与对话同宽、紧贴底部）** | "打字的地方在你读的地方下面" |
| 右 / 下 | 过程（思考/工具） | **次要**，默认收起或窄条 |
| 底 | 状态栏（一行） | 全局读数，不参与阅读 |

**我们现在的形状（实测截图）**：

```
┌ Session ─────┐┌ Dialogue ────────────────┐
│ 树           ││                          │
└──────────────┘│                          │
┌ 工具 ────────┐└──────────────────────────┘
│（没有标签）  │┌ 过程（思考/计划）─────────┐
└──────────────┘└──────────────────────────┘
```

**三处不符直觉**：
1. **输入框不在"对话下方"**——它被画在 chat 槽底部，而 chat 槽与对话槽是**上下两块**，输入视觉上远离对话；
2. **过程/工具占了与对话同宽的两条带**（各 6 行），把阅读区压扁；而它们按"按需"原则应**默认窄/收起**；
3. **状态栏把 `[src:live]`、`[nodes:hidden]`、`SENSORS:` 挤在一行**，读数一多就截断（之前 `[layout:1 u` 就被截断过）。

### J.3 建议的最小改法（不动协议，只改 manifest 的 grid 与默认高度）

```
rows:
  1) middle: [ sidebar 22% | conversation 78% ]     ← 保持
  2) chat:   100%（**高度 3 行**：输入一行 + 提示一行 + 边框）
  3) trajectory: 100%（**高度 4 行，默认收起为一行摘要**）
固定底部 status: 1 行
```

**判据（两向）**：
- **正向**：输入框所在矩形的 **y 坐标必须大于对话正文矩形的 y + height − 1**（"在对话下方"是几何事实，不是感觉）；
- **反向**：把输入框挪回对话上方 ⇒ 该判据必须红。

## 附录 K · "八分钟没有回答"的诊断（2026-12-10 · 来自真实使用读数）

**用户实测时间线**：

```
22:58  你：你可以做什么?      → 无回复
22:58  你：请回答?!           → 无回复
23:06  你：请回答?我的问题     → 回答出现（约 8 分钟）
```

### K.1 诊断（三条，逐条对应代码）

| 现象 | 机制 | 代码位置 |
|---|---|---|
| **等待期间屏幕完全不动** | 动作请求是**在事件循环里 `await` 的**：`handle_key → send_action_request().await` ⇒ 循环被占住 ⇒ **不重绘、不处理心跳、不响应按键** | `ui/src/app/handler.rs` 的 `send_action_request` 调用点 |
| **回答整块到达**（不是流式） | anaphase 的 delta 是**推理计划**，答案只在收尾帧 ⇒ 真链**没有答案流**（附录 H.2 第 2 条，已登记为"有意延迟"） | `anaphase` 推理输出形态 |
| **看不到 thinking** | 同上：推理增量没被当作可展示内容；过程带只在**快照更新时**变化，而快照在等待期间也不更新 | `live-agent` 的 `delta_of` 只喂 `full`，不发事件 |

⇒ 三者其实是**同一根**：**等待期间没有"正在做什么"的流**。

### K.2 最小改法（按代价排序，均不改协议）

| # | 改法 | 代价 | 判据 |
|---|---|---|---|
| **K-a** | 动作请求**不阻塞事件循环**：spawn 出去，结果经 channel 回来；等待期间照常重绘 | 中（一个 channel + 状态位） | **等待期间每秒至少重绘 1 次**（用既有 `render_calls` 计时）；反向：改回同步 await ⇒ 计数停止 ⇒ 红 |
| **K-b** | 状态行显示**已等待秒数** | 小（复用 `last_response`） | 等待 5s 后状态行含 `…` 与秒数；不显示 ⇒ 红 |
| **K-c** | 回答按块上屏（已有 `blocks`） | 小（复用） | 追加块 ⇒ 只重画尾部（已有判据） |

**K-a 是根，K-b 是立刻能感知的改善**（"它在跑"与"它死了"必须可区分——这正是我们记的"空屏与卡住不可区分"）。

### K.3 为什么这轮不动手

K-a 要改**事件循环的阻塞点**，牵动按键处理与动作响应两条路径；上下文不足时动它，风险是把"卡 8 分钟"换成"永远不一致"。
**先记死诊断与判据，下一轮从 K-a 开始。**

## 附录 L · 测试纪律（硬规则，2026-12-10）

> **TUI 端到端断言禁止直接搜索 pty 原始字节流**；必须先经终端还原
> （`cellrix_transport::screen::screen_text`）读回屏幕文本再断言。
> **未通过还原器自证的断言，不得声称"上屏已验证"。**

**为什么**：渲染器逐格发光标移动，`[think:41]`、`账本` 这类字符串会被转义序列切开。
本会话因此误判**五次**（CJK 搜索、pyte 未 resize、`/tmp` 被清、`message_id` 判读、`[think:N]`）。

**还原器的自证**（`transport/src/screen.rs` 的测试）：
用"光标定位 + 分段写入"拼出一个已知字符串——**原始流里它是断开的**，还原后必须连起来。
自证不过 ⇒ 还原器不可用 ⇒ 不得用它下结论。

**未做到的**：还原器只实现 TUI 用到的子集（CUP / ED / EL / CR / LF / 可打印字符），
**不是通用 VT100**；遇到新控制序列要在自证里补一条，而不是"应该没问题"。

## 附录 M · 布局的第一性原理（2026-12-10 · 参照 DSH 实现，不参照其样式）

**不再是补丁**：先把"屏幕到底在表达什么"定死，再让所有面板从它推出来。

### M.1 第一性原理：屏幕上是**一条时间轴 + 三个层次**

| 层次 | 是什么 | 该占多少 | 该不该滚 |
|---|---|---|---|
| **主体** | 对话时间轴（用户与助手的往返） | **最大**，唯一主滚动区 | ✅ 只有它滚 |
| **附属** | 过程（思考 / 工具 / 命令），**属于某一条助手回答** | 折叠时 1 行/条，展开时**有高度上限** | 展开时内部滚 |
| **状态** | 读数（三灯 / 源 / 计数 / 传感器） | 底 1–2 行，**不参与阅读** | ❌ |

**推论（这就是"不补丁"的地方）**：
- 过程**不是**第十个面板，而是**助手消息的一行**（DSH：`ReasoningRow` 挂在消息里）；
- 状态栏**不承载内容**（思考正文、复制内容都不该进它）；
- 输入**永远贴底**，与对话同宽（DSH 与各家一致）。

### M.2 采纳 DSH 的**展示策略表**，而不是散落 if

DSH `packages/client/ui-chat/src/client/presentation-policy.ts` 用**一张表**定义四档视图能力：

```ts
interface ChatPresentationPolicy {
  foldCompletedTurns: boolean          // 一轮结束后把过程折起
  stepGrouping: 'collapsed'|'history'|'none'
  liveProcessDetail: boolean           // 组标题里显示"正在跑的"细节
  settledReasoningPreview: boolean     // 思考结束后，折叠行给首行预览
}
```

四档：`compact / standard / detailed / verbose`。**渲染器只读字段，不比较 mode** —— 加一档只改表。

⇒ 我们照搬**结构**（TS → Rust 的 `struct PresentationPolicy` + 常量表），
**默认 `standard`**：`foldCompletedTurns=true · stepGrouping=collapsed · liveProcessDetail=true · settledReasoningPreview=true`。

### M.3 思考行（Thinking）的语义：照 DSH 的 `ReasoningRow`

| 状态 | 显示什么 | 依据 |
|---|---|---|
| **流式进行中** | **最新完成段落的首行**（随段落完成推进） | DSH `latestCompletedParagraphFirstLine` |
| **已结束（settled）** | 同一规则的首行 + `Think` 图标 + **用时** | `settledReasoningPreview` |
| **展开** | 完整文本（不改写、不翻译），悬浮框**高度上限 + 内部滚动** | DSH `DisclosureRow` + `MarkdownText` |

**关键**：DSH 的折叠摘要是**"最新完成段落的首行"，不是第一行，也不是最后一行**——
这比我们刚才的"取最后一行"更稳（不会显示半句）。

### M.4 判据（几何 + 策略表，全部可红）

| # | 判据 | 反样本 |
|---|---|---|
| 1 | 输入框矩形的 `y` **大于**对话正文矩形底边 | 输入在上 ⇒ 红 |
| 2 | 对话正文宽度 ≥ 总宽 **70%** | 过程面板抢到 50% ⇒ 红 |
| 3 | 过程展开时高度 **≤ 上限**（如 12 行）且可内部滚动 | 无限增长 ⇒ 红 |
| 4 | 一轮结束 ⇒ 过程收起为**每轮 1 行** | 不收起 ⇒ 红 |
| 5 | 状态栏**不含正文**（无思考文本、无复制内容） | 出现 ⇒ 红 |
| 6 | 策略表：改 `compact` ⇒ 过程默认不展开；改 `verbose` ⇒ 全展开 | 任一档改表无效 ⇒ 红 |

### M.5 迁移顺序（每步独立可验，不做大爆炸）

1. **策略表**（纯数据 + 一条"渲染器不比较 mode"的判据）；
2. **布局**：对话占主体、输入贴底、状态栏瘦身（判据 1/2/5）；
3. **思考行**接策略表（判据 6 + M.3 语义）；
4. **折叠/展开** + 高度上限 + 内部滚动（判据 3/4）。

## 附录 N · 与 `VISION.md` 的对齐检查（先查冲突，再谈采纳）

**为什么要查**：附录 M 的 IA（"一条时间轴 + 三层次"）来自 DSH——一个 **chat 客户端**。
Cellrix 的定位不同，存在**生搬硬套**的风险。逐条对照 `VISION.md`：

| VISION 条款 | DSH 式做法 | 冲突？ | 处置 |
|---|---|---|---|
| §二 **语义投影终端**：屏幕是**确定性语义单元格网格**，人看布局、AI 看语义拓扑 | DSH 的 DOM/CSS 布局与"分组/座位"是为**单一重心（对话流）**优化 | **部分冲突** | **采纳"层次"（主/附/状态），不采纳"单一滚动区"作为本体**：grid 仍是本体，滚动只是其中一层的属性 |
| §三 **隐性化 ≠ 删除**：任何退出默认视图的内容**必须留取回路径** | DSH 的折叠仍可展开（符合） | **不冲突** | 折叠必须配"可展开 + 可追溯"（我们已有 `[nodes:hidden]` 计数与 `blocks`） |
| §三 **Helix 是生命体，人是教养者** | DSH 是工具型客户端（面向操作员效率） | **冲突（方向层）** | **不采纳** DSH 的"操作员效率优先"取舍：凡是**让 Helix 自己看得见自己**的表达（语义拓扑、相态、计数）**优先于**"少占屏幕" |
| §四 **grid 是视图层本体依据** | DSH 无 grid 概念 | **冲突** | **策略表只描述"四条能力"**，不得引入"DOM 式组件树/座位"作为第二本体 |

### N.1 结论（采纳边界）

**可采纳（结构层）**：
1. **展示策略表**（四档 × 四能力）——已落地 `ui/src/presentation.rs`；
2. **过程 = 消息的一行**（不是新面板）；
3. **折叠摘要 = 最新完成段落的首行**；
4. **展开有高度上限 + 内部滚动**。

**不采纳（本体层/方向层）**：
1. **"对话流是屏幕唯一重心"** —— Cellrix 的 grid 才是本体，侧栏/过程/状态同为**语义区**；
2. **DOM 式 Group/Slot 组件树** —— 会造第二本体（违反"事实单源"）；
3. **操作员效率优先的默认折叠** —— 与"Helix 自己看得见自己"冲突；
   ⇒ 我们的默认档仍是 `Standard`，但**语义拓扑（grid）不因档位而消失**。

### N.2 判据（防止滑向 DSH 本体）

- **判据 A**：任何档位下，**语义区数量不变**（只有显隐与高度变）⇒ 档位改变不得减少 zone；
- **判据 B**：折叠的内容必须能**按 id 取回**（沿用 `hidden_nodes` / `blocks` 的既有判据）。

> 一句话：**借 DSH 的"层次感"，不借它的"单重心"。** 前者是经验，后者是它的定位。

### N.3 四条精度点（2026-12-10 · 逐条回答）

**① "借层次不借单重心"是否可分离？** —— 可分离，且必须写清借的是**哪一种层次**：

- **借**：`grid zone` 之间的**层次**（主体/附属/状态）与**附属内部的折叠层次**（过程行 → 组 → 展开）；
- **不借**：**"对话流是唯一重心"**——它把"主体"当成了屏幕上唯一的语义区。
- ⇒ 我们的"主体"是**grid 的主区**（当前是对话，但**主体身份由 grid 声明**，不由代码写死）。
  这条直接回答"是否隐含单重心"：**不隐含**，因为主体是 grid 的属性，不是对话流的属性。

**② 判据 A 的"语义区"要定义** —— 枚举（不是形容词）：

```
zone ∈ { sidebar | conversation | trajectory | chat }   ← manifest grid 的声明行
```
⇒ 判据 A 精确为：**任何档位下，`zone` 集合不变**（只有 `rows/width` 与显隐变）。

**③ 判据 B 的取回必须是**用户可达**：
- 折叠的思考/过程：按 `Enter`/`Space` 展开（键位来自 keymap 数据，**不写死**）；
- 被 `when` 挡下的面板：状态栏 `[nodes:hidden N]` + 一键列出被挡项；
- **不接受**"系统内部能取回"当作可追溯。

**④ grid 本体落地程度** —— 现状：**已落地到"声明 + 绑定 + 落空计数"**（`GridSlot` / `slot_binding` / `unbound_nodes`），
但**分区语义（主体是谁）尚未由 grid 声明**，现在隐含在槽位名里。
⇒ **暂挂**：层次暂按 `panel` 实现；**grid 落地声明"主体 zone"时迁移**，避免两套结构并存。
迁移判据：manifest 能声明 `role: primary|auxiliary|status` 后，代码里不再出现按槽位名猜角色的分支。

### N.4 布局判据的顺序（采纳 DS 建议）

1. **状态栏不承载正文**（影响空间分配，先做）；
2. 输入贴底；
3. 对话主体 ≥ `conversation_min_pct`（**可配置**，默认 70）；
4. 档位不改 `zone` 集合。

### N.5 禁魔法值（本轮已落）

| 量 | 默认 | 覆盖（环境） |
|---|---|---|
| 对话最小占比 | **70%** | `CELLRIX_CONV_MIN_PCT` |
| 过程展开上限 | **12 行** | `CELLRIX_PROCESS_MAX_ROWS` |
| 状态栏行数 | **2** | `CELLRIX_STATUS_ROWS` |
| 思考摘要字符数 | **96** | `CELLRIX_THINK_SUMMARY_CHARS` |

**非法值 ⇒ 回落默认，并记一条 note（不静默）**；判据见 `presentation::tests`。

## 附录 O · 按需与自适应（2026-12-10 · 不写死，留冗余）

**原则落地**：不是"给每个面板一个固定高度"，而是**内容决定需要多少，上限决定最多给多少**。

| 层 | 按需（小） | 上限（冗余） | 现在做到了吗 |
|---|---|---|---|
| **过程带内容** | 内容短于可视区 ⇒ **全显不滚**（`process_window` 的 `total <= h` 分支） | 超过 ⇒ 窗口 + 内部滚动 | ✅ |
| **过程带高度** | 4 行（`CELLRIX_PROCESS_ROWS`） | 可配到 6（留冗余） | ✅ 可配，判据封顶 |
| **输入带高度** | 3 行（`CELLRIX_CHAT_ROWS`） | 可配到 4 | ✅ 可配，判据封顶 |
| **状态栏** | 1–2 行（`CELLRIX_STATUS_ROWS`） | 读数超长 ⇒ **显式降级**（不静默截断） | ⏳ 判据已有，降级策略未定 |
| **对话阅读区** | 拿剩余全部高度（`middle` = 剩余百分比） | — | ✅ |
| **思考摘要** | 最新完成段落首行（≤ `CELLRIX_THINK_SUMMARY_CHARS`） | 展开 = 全量 + 高度上限 | ⏳ 展开未做 |

### O.1 为什么"默认值也要可配"
默认值是**当下取舍**，不是真理（`70%`、`4 行` 都是）。写死 ⇒ 调档没有单一入口、也没法被审计。
现在的做法：**一处定义 + 环境覆盖 + 非法值回落并记 note**。

### O.2 为什么必须留冗余
- 过程带 4 行：长过程要能"多给两行"而不改代码 ⇒ 上限设 6；
- 状态栏 2 行：第二行留给**降级策略**（放不下的读数移到第二行，而不是丢）；
- **冗余不是浪费**：它是"上限内仍可按需"的空间，没有冗余就只能写死。

### O.3 下一步（自适应部分）
1. **一轮结束 ⇒ 过程带收到 1 行摘要**（`fold_completed_turns`）；`verbose` 档不收；
2. **状态栏降级落到第二行**（而不是截断）；
3. 判据：任一档位下 `zone` 集合不变；折叠内容可按 id 取回。

## 附录 P · 可调 vs 不可妥协（2026-12-10 · 分辨表）

**用户裁定**：自适应是**能力**，不是"什么都能改"。有些值一旦可调，就会"牵一发动全身"。

| 类别 | 项 | 处置 |
|---|---|---|
| **可调（按需/自适应）** | 对话占比、过程带高度、输入带高度、思考摘要字数、展开保留字数、视图档位 | 一处定义 + 环境覆盖（默认值就是当下取舍） |
| **不可妥协（硬约束）** | ① 读数**不可消失**（`status_rows ≥ 1`）<br>② **输入必须在阅读区下方**<br>③ **列宽之和 == 行宽**（不重叠不溢出）<br>④ **任何 zone 不得被压成 0**<br>⑤ **状态栏不含正文**<br>⑥ **折叠内容可取回**<br>⑦ **语义区集合不随档位变** | **夹紧 + 说明**；越界**不静默接受**；各有判据 |

**实现（本轮）**：`LayoutLimits::clamp()` ——
`status_rows < 1 ⇒ 1`（读数不可消失）、`conversation_min_pct` 夹进 `[10, 90]`（否则别的区被压没）、
`process_max_rows < 1 ⇒ 1`、`think_summary_chars < 8 ⇒ 8`，**每条越界都记一条 note**。

**判据**：`non_negotiable_limits_cannot_be_configured_away` ——
把 `status_rows` 配成 0、把占比配成 100 ⇒ 必须被夹回，且 notes 数量正确。

**为什么不能把硬约束也做成可调**：
> "可调"意味着**任何人都能在不改代码的情况下改变行为**；
> 而"读数消失/输入跑到上面/内容丢失"属于**功能删除**，不是**口味差异**。
> 让它们可调，等于把"删功能"做成一个配置项——这正是本周反复修的"静默消失"族。

## 附录 Q · 自适应断点与降级规则（2026-12-10 · 规划先行，细节靠"行而后知"）

**前提**：附录 P 已把"可调 / 不可妥协"分开。这里只规划**可调**的那部分如何按屏幕变化。

### Q.1 断点（按**可用宽度**，不按设备名）

| 断点 | 宽度 | 侧栏 | 过程带 | 状态栏 | 说明 |
|---|---|---|---|---|---|
| **W** 宽 | ≥ 100 | 25%（可调） | 4 行（可配 6） | 2 行 | 现在这档 |
| **M** 中 | 60–99 | **收成 1 行导轨** | 3 行 | 2 行 | 侧栏从"内容"变"图标/名称" |
| **S** 窄 | 40–59 | **隐藏**（显式标记） | 2 行 | 1 行 | 手机竖屏档 |
| **XS** 极窄 | < 40 | 隐藏 | **隐藏** | 1 行 | 只剩对话 + 输入 |

**高度断点**：`height < 15` ⇒ 过程带隐藏（显式标记），因为"看得见两行"比"挤掉对话"更糟。

### Q.2 降级必须**显式且可数**（不可妥协项）

| 规则 | 反模式（禁止） |
|---|---|
| 隐藏的区**必须**在状态栏报数：`[zones:sidebar]` 之类 | 压成 0 宽/高、或静默消失 |
| 隐藏的内容**可按需取回**（键位/命令） | 隐藏即删除 |
| 断点切换是**布局变化**，不是**功能删除** | 小屏就没有该功能 |

### Q.3 不做的事（避免过度设计）

- **不做**断点的自动学习/记忆（先固定规则，有真实使用再说）；
- **不做**每档单独一套布局代码（同一份 grid + 断点参数，避免"N 套布局"漂移）；
- **不做**"压缩式适配"（把 25% 压成 10%）——**小屏是切换布局，不是压缩布局**。

### Q.4 判据（下一步实装时逐条落）

1. 每个断点下：**渲染出的 zone 集合 == 该断点声明的集合**（不是"看起来对"）；
2. 被隐藏的 zone **在状态栏有计数**；
3. 断点切换**不改变**：输入在阅读区下方、列宽之和 == 行宽、读数不消失；
4. 同一份 grid 在三个断点上都能产出非零矩形（已有 `proportional_at_any_size.rs` 打底）。

> **行而后知**：断点的具体数值（100/60/40）与栏高（4/3/2）先在实装里跑起来，
> 有真实使用反馈再调——**不在这里一次拍死**。

## 附录 R · `think` 到底是什么（2026-12-11 实测更正）

**之前我写错过两次**：先说"delta 是推理计划"，后又说"答案不流"。直测 `/v1/chat` 一轮：

| 字段 | 长度 | 内容 |
|---|---|---|
| `think` | **176** | **模型推理**："用户问了两个问题：1. 1+1等于几？2. 顺便说一句你的身份…" |
| `delta` | **132** | **答案正文**："1+1 等于 **2**。关于我的身份：我是 **Dash**…" |
| `reply` | 132 | 收尾定稿（= 答案全文） |

⇒ **`think` = 具备推理能力的模型的思考过程**（DSH 的 Think 行就是它），
**`delta` = 答案流**，两者**不同**且**都在流**。

### R.1 由此定下的三件事
1. **Think 行渲染的是 `think`**（推理），**不是** `delta`（答案）——两者必须分开；
2. **答案逐块上屏**是对的（`delta` 非空即转发）；
3. **不再把 `delta` 描述为"计划"**：那是某段时间的实况（模型只回流计划），不是通例。

## 附录 S · 五条精度的落地（2026-12-11 · 按 DS 意见）

**① 离屏 ≠ 真机**：`history_text_is_drawn_once` / `the_think_row_carries_reasoning_and_not_the_answer`
状态 = **离屏绿 · 真机待验**（一次成功对话后再改口）。

**② 规则沉淀（编码族第 N 次）**：**终端文本禁止按字节切片**，一律按**字符边界**或**单元格**切。
`transport/src/screen.rs` 的还原器按 `char` 迭代（已满足）；测试里按宽度排行也必须走 `chars()`。

**③ `0ms` 的语义**：不显示 ≠ 0。`ToolCallEnd` 不带耗时 ⇒ 显示 `tool calc ✓`，
含义是"**未知**"，不是"零耗时"——代码注释已写明。

**④ 加 `ms` 字段前的连锁面（已数）**：`ToolCallEnd` 触点 **13 处**
（协议定义/折叠 `tool_trail`/TUI 两处/夹具两处/协议测试五处/注释）。
> 阈值判断：**>5 ⇒ 按"小型协议迁移"走**（先估面、再分批、每批有判据），不"顺手加"。

**⑤ Think 判据的覆盖范围**：当前只验**第一条** Think 行
⇒ **前提标注**：一个消息里**当前只有一个 Reasoning 块**（`push_reasoning` 已把交替增量并成一段）。
若将来允许多段推理，此判据需扩展为"逐段验"。

## 附录 T · "晚到增量"处理的性质与边界（2026-12-11 · 按 DS 意见）

### T.1 门控语义 = **本轮是否已定稿**，不是"屏幕上是否可见"
`stream_closed` 一经置真就**锁存**到下一轮开始（Enter）：用户滚走、状态行被别的内容覆盖都**不影响**门控。
`[chat:reply]` / `✗` 只是**触发它的可见读数**，不是状态本身。**这一点必须在代码里说清**（否则会被误读成"看屏幕决定行为"）。

### T.2 丢弃是否损失信息（已核）
定稿到达时，正文块被**整块替换为权威回复**；此后到达的 `delta` 属于**同一段答案的重发**（实测两份内容同源）。
⇒ 丢弃**不丢信息**。**具名前提**：若将来"定稿之后仍有新内容"（例如工具补写），必须先扩展协议
（把定稿后的增量作为**新块**而不是追加正文），否则这条丢弃会变成静默丢数据。

### T.3 判据两向（已有 `ui/tests/late_deltas_are_ignored_after_final.rs`）
- 正向：先增量后定稿 ⇒ 一份；
- **反向（核心）**：定稿后仍有增量 ⇒ 守卫必须丢弃（否则两份）。

### T.4 这是**止损**，不是根治
根治 = **流对象生命周期**（`opened → chunks → completed|failed`），**所有通道共享"本轮定稿"状态**。
现在的做法只在正文通道上锁存；工具通道若出现同类顺序问题，修法**不通用**——
⇒ 生命周期是下一步的结构性工作，不是这张补丁的延伸。

## 附录 U · 会话选择（经历卡片的入口）——方案先行（2026-12-11）

**用户问题**：无法选"会话"，于是没法"继续"某段对话。

### U.1 事实（已有，不需要新建数据）
- anaphase 已有 **`GET /v1/sessions`**：返回 `periods[]`，含 `period_id` / `job_id` / `preview` / `last_ts` / `count`；
- **`POST /v1/chat` 支持 `job_id`**：带上它就是在**继续**该会话（不加则开新会话）。

⇒ **能力齐全，缺的是"选择入口"**——不是缺数据，也不是缺协议。

### U.2 分三步（每步独立可验）
| 步 | 内容 | 判据 |
|---|---|---|
| **1** | 桥把 `/v1/sessions` 的最近 N 条发布成侧栏节点 `sessions`（只读） | 节点存在、条数 = min(N, 实际)、每条含 `period_id` 与 `preview` |
| **2** | 选择：`alt+j/k` 移动、`alt+Enter` 发动作 `resume_session{period_id}` | 动作携带的 id **正是**所选行；未选时动作不可发（不静默用默认） |
| **3** | 桥收到后把 `job_id` 设为该 period 的 job，后续消息继续该会话 | 下一轮 `/v1/chat` 带 `job_id`；anaphase 侧 `/v1/sessions` 里该 job 的记录增加 |

**状态显示**：侧栏当前选中的会话行前加 `▶`，并在状态栏显示 `[session:<period前8位>]`——**"我在哪段对话里"必须有屏上答案**。

### U.3 不做
- 不做"新建/删除/重命名会话"（那是另一层，已有 `/v1/sessions/rename`，先不接）；
- 不把会话列表缓存到本地（**事实单源在 anaphase**，每次拉取）。

## 附录 L.1 · 缓冲区断言规则（2026-12-11 · 与"禁止直接搜字节流"并列）

> **TUI 缓冲区断言禁止直接 `contains` 原始字符串**：
> 宽字符在缓冲区里占**两格**（第二格是占位），相邻中文之间因此夹着空格；
> 断言前必须**去掉占位空格**（`replace(' ', "")`）或**按单元格切分**后比较。
> `transport/src/screen.rs` 的还原器同样按**单元格**处理，不按字节。

**来历**：`contains("调用模型失败")` 在同一帧里明明有字却返回 false；
第 N 次"字节/字符/单元格"混淆。规则化，不再每次记一笔。

## 附录 W · F3 的三个前置确认（2026-12-11）

1. **数据只来自 `Blocks`**：过程块的内容全部出自 `ChatEntry.blocks`（② 的快照经桥转成块），
   **不新造第二份过程状态**；
2. **状态放 `App` 局部**：`think_expanded` / `think_scroll` / `process_scroll` 都是视图状态，
   与 `chat_scroll` 同族，**不进 `AppState`**；
3. **滚动域分离**：`PgUp/PgDn` = 对话区（`chat_scroll`）；`alt+↑/↓` = 思考块内部（展开时）或过程带；
   判据：展开长块时按 `alt+↑/↓`，**对话区滚动位置不变**。

### I.7 落地记录（2026-12-11 · append-only；I.6 的"下一步"已做完）

I.5 那行读数（装配 8 · 参照物 6）当时的结论是"参照物窄了"。本轮按 I.6 的三条修完，并把**对账口接线**：

| I.6 要求 | 现状 |
|---|---|
| `rows_of` 收 per-message 可用宽度 | `msg_geometry::avail_width(width, prefix_width)`；前缀宽由调用方按 `"{who} {ts}  "` 给（错误行 `"  "` = 2） |
| 对比范围排除输入行 | 记录区基准 `record_base`，输入/状态行在基准之外 |
| 修完长消息不再告警；prefix +1 ⇒ 重新告警 | 真链实测见下（AGREE / 变异后 MISMATCH） |

**必须先说的一件事**：对这棵树做完测量后，`msg_geometry` 当时**一个调用方都没有**（只有它自己的单元测试）——
即"参照物在、对账口不在树上"。I.5 的读数因此是**历史读数**，不是当前状态。本轮把它接上，
并且把诊断行做成**纯 ASCII**（`[chat-geom] verdict=…`），因为在终端字节流里搜宽字符是已被禁止的读法。

**读数（真链 · `live-agent` · `CELLRIX_DEBUG_CHAT=1` · 90×34）**

```
修好后：  [chat-geom] verdict=AGREE rows=5        （长消息折行，逐项一致）
变异1：   [chat-geom] verdict=MISMATCH assembled=5 oracle=4   （把宽度退回"整条宽度"）
```

⇒ 判据**能红**：同一句话、同一尺寸，只改宽度模型，就从 AGREE 变 MISMATCH（与 I.5 的 8 vs 6 同族）。

**判据位置**

- 常跑（CI）：`ui/src/widgets/msg_geometry.rs` 单元测试 5 条——分界/总数两向、宽度模型、历史 8 vs 6 必须判红、
  未建模块必须**具名 SKIP**（不报 AGREE）、以及**元判据**：参照物行数必须与装配原语 `wrap_with_indent` 逐数相等。
- 真链（`#[ignore]`）：`cli/tests/chat_geometry_agrees_in_a_real_pty.rs`——至少一帧 AGREE、全程无 MISMATCH、
  且 AGREE 那一帧行数 > 1（否则"对上"可能只是空记录）。

**具名不建模**：思考块（折叠 1 行 / 展开成窗口）与工具块（每次 1 行）参照物不算 ⇒ 含这两类块的条目走 `SKIP`，
**不**把"没建模"当成"对上了"。`SKIP` 的原因分两种：`unmodelled_blocks`（有过程块）、`no_messages_in_this_draw`
（本帧记录区没有消息——例如夹具链根本没有 `conversation` 槽）。

**夹具链的具名局限**：`mock-agent` 的 grid 只有 `sidebar/chat/trajectory`，没有 `conversation` 槽
⇒ 历史面板不会被画 ⇒ 夹具上只能看到 `SKIP`。要读 AGREE 必须真链（这也是 e2e 用例标 `#[ignore]` 的原因）。

### I.8 夹具链补上记录面板（2026-12-11 · append-only；CI 从此能读记录区）

I.7 里具名的局限是"夹具链没有 `conversation` 槽 ⇒ 记录面板不会被画 ⇒ 夹具上只能读到 `SKIP`"。
本轮回补，因为"只能靠人手动跑真链"意味着 **CI 对记录区零覆盖**（折行、几何、对账全在无人跑的那一侧）。

改动（夹具，不是生产）：

- `mock-agent` 的 grid 与真链同形：`middle{sidebar 26% | conversation 74%}` + `chat`(3 行) + `trajectory`(4 行)；
- 新增 `history` 节点（`TextPanel` + `content={"history": true}`，槽位 `conversation`）——
  `id` 必须是 `history`，渲染器的记录面板钩子正是这个 id；
- 订正一处陈旧注释：`chat` 槽的 `needs_input` 节点在 F1 之后**只画输入行**，记录在 `conversation`。

参照物同时补一格：**工具块建模**（每个恰 1 行）。理由不是"顺手"——不建模它，真链上几乎每条回答都带工具块
⇒ 对账口会被具名跳过到几乎不判（实测：补之前夹具链只读到 `SKIP reason=unmodelled_blocks`）。
思考块仍**不建模**（折叠 1 行 / 展开成窗口，行数依赖轮次与折叠档）。

**判据**：`cli/tests/chat_geometry_agrees_in_the_fixture.rs`（**CI 常跑**，只用在库夹具、无外部依赖）：
至少一帧 `AGREE` · 全程无 `MISMATCH` · `AGREE` 那帧行数 > 1。

**读数与变异（真跑）**

```
夹具链： [chat-geom] verdict=AGREE rows=8          （400 字回答折行 + 2 个工具块）
M-a 宽度退回"整条宽度"  ⇒ MISMATCH assembled=8 oracle=7 ⇒ 用例红
M-b 工具块不进模型      ⇒ MISMATCH assembled=8 oracle=6 ⇒ 用例红
M-c 夹具不推记录面板    ⇒ 「本次未执行」              ⇒ 用例红
```

**一处自己的假绿先被抓住**：M-c 第一次跑却是**绿**的。先怀疑仪器：单目标 `cargo test` 不会重建
`mock-agent`，我改的源码根本没进二进制 ⇒ 跑的是旧夹具。用例已改为"不存在**或**源码比二进制新就重编"，
复跑即红。记在这里，因为它是"变异不红"最容易被误读成"判据没用"的那一类。

### I.9 P1-b「只重画最后一条消息」：**延后**（2026-12-11 · 有读数，不是推演）

路线图把 P1-b 列为 P1（依赖 P1-a，已完）。本轮先量成本，再决定做不做——
因为 P1-b 的收益是"少装配几行"，而**行数不是成本，一帧的固定开销才是**。

**读数**（`ui/tests/assembly_cost_reading.rs`，可复跑：
`cargo test -p cellrix-ui --test assembly_cost_reading -- --ignored --nocapture`，120×34，`TestBackend`）

```
msgs= 1  一帧 ≈ 2.92ms     ← 固定开销：边框 / 尾部输入+状态 / 后端 diff
msgs= 2  一帧 ≈ 3.02ms
msgs= 4  一帧 ≈ 3.24ms
msgs= 8  一帧 ≈ 3.69ms
msgs=24  一帧 ≈ 4.04ms     ← 记录区已被 24 行填满
msgs=64  一帧 ≈ 4.05ms     ← 与 24 同（多出来的不画）
```

⇒ 边际 ≈ **0.05ms/条**；固定 ≈ **2.9ms**（约占帧时间 72%）。
⇒ 做到"只重画最后一条"，本读数下最多省 ≈ **1.1ms（~28%）**。

**为什么现在不做**（按哲学决策链-2 的顺序，不是拍脑袋）：

| 项 | 判断 |
|---|---|
| 运行事实 | 3–4ms/帧，一帧一次 delta；一条 500 token 的回答 ≈ 1.5–2s 的绘制成本，未见抖动/掉帧读数 |
| 确定性 | P1-b 要一份"上一帧每条消息的起始行"缓存 ⇒ 新增**隐式状态**，错偏移即残影（确定性风险） |
| 事实单源 | 该缓存是装配结果**第二份表达**；现在装配是纯函数（输入→行），缓存会引入"缓存与输入不一致"这一整族 bug |
| 极致节能 | 链-2 里排**最后**，且本节无预算门可依；为 ~28% 的帧时间引入上面两条，杠杆不成立 |

**触发条件（可观测，命中才做）**——三者任一：

1. 单帧装配 > **8ms**（≈ 现读数 2×，界面上开始接近 16ms 的可感门槛）；
2. P4「长会话虚拟化」被真负载证据触发（那时"按消息切子区"与 P1-b 是同一件事，一起做）；
3. 真机上出现**肉眼可感的绘制卡顿**且能指向记录区（要有读数，不接受"感觉"）。

**日落**：`2027-01-31` 复查。届时若三条从未命中 ⇒ 本条**继续挂着**（不删：P4 会把它带起来），
并把读数行追加到本节（append-only）。

**将来若做，优先形状**：不是"缓存每条的行"，而是**把记录区按消息切成独立子区**（结构分层）——
那样"只重画最后一条"是**几何的后果**，不是缓存的后果。这条留给 P4。

### I.10 回落路径（上游不可达）丢了记录面板（2026-12-11 · 已修 + 判据）

I.7/I.8 只处理了"夹具链没有记录面板"。同日实测发现**回落路径**同样没有，而且更严重——
那正是最需要看得见记录的时刻（上游抖动 = 用户不知道刚才问了什么）。

**读法**（不需要活链，端口关着即可）：

```
ANAPHASE_ENDPOINT=http://127.0.0.1:59999 \
  cargo run -p cellrix-cli -- snapshot --mode stdio --exec target/debug/live-agent
```

修前 `Slot active nodes: chat / sidebar`——**没有 `conversation`**，节点数 3，屏上只剩一个 `[ Dialogue ]` 空框。
根因：`live-agent` 的**回落 grid** 与真链投影不同形——真链把右列给 `conversation`（记录），回落把右列给了 `chat`（输入行）。

**修**：回落 grid 与真链同形（`middle{sidebar 26% | conversation 74%}` + `chat` 3 行 + `trajectory` 4 行），
并补 `history` 节点（`id=history`，`content={"history": true}`，槽位 `conversation`）。

**判据**：`cli/tests/fallback_keeps_the_record_panel.rs`（CI 常跑，无活链）
— ① `conversation: history` 且 `history -> ` 有矩形；② `chat: chat_1` 仍在（不许"修好记录却打不了字"）。

```
M-1 回落 grid 退回 chat 列   ⇒ ①红
M-2 不推 history 节点        ⇒ ①红
M-3 去掉 chat 行             ⇒ ②红
```

**一条重要的量具边界**（实测）：`[chat-geom]` 对账口**看不出这个缺陷**——M-1 下它照样报 `AGREE`，
因为记录区内部的几何自洽。槽位放错是对账口**管不到**的量。⇒ 槽位类判据只能用槽位读数，不能拿对账口的绿代替。

**同时测到的两处静默降级**（未修，具名）：

1. 未绑定/无槽的节点会被布局**塞进 `sidebar`**（M-1 下 `sidebar: history`，会话树被挤到下半）——静默降级，屏上没有说明；
2. `snapshot` 读数 `Focus: guarded_1`，而该节点被 `when` 条件挡下、本帧**不可见**（节点数 3）：
   焦点落在看不见的节点上。这条是下一格的候选（判据形状：焦点 id 必须 ∈ 本帧可见节点集）。

### I.11 P3「真链真流式（答案流与计划流分离）」：日落已到，但**日落不销账**

路线图 P3 的日落条件写的是"= P1 收尾"。P1-a 已完、P1-b 已按读数延后（I.9），⇒ **日落到了**。
按纪律：**日落是复查信号，不是销账理由**。本轮复查结论 = 接上**硬判据**，结构分离仍未做，继续挂账。

**修的问题（实测，不是推演）**：计划是**事后**判的——等流结束看 `full.starts_with('{')` 才知道刚才是计划；
可每一块 delta 到达时**已经转发**给视图，于是计划 JSON 先进了对话记录，靠收尾的权威回复**覆盖**才看不出来。
覆盖是"最后谁说了算"，不是"从没出现过"。

**修法**：`StreamGate`（`live-agent`）——首块（去空白）以 `{` 开头 ⇒ 判计划 ⇒ 本轮**一块都不转发**，
答案取自收尾帧 `reply`；否则逐块照转发。**具名代价**：用户真的要一段 JSON 答案时，它失去逐块上屏（收尾一次性出现）。

**真链读数（同一提示词，只改闸）**

| 条件 | 转发进正文的块数 `[tui-text]` | 屏幕 `"calls"` 次数 |
|---|---|---|
| 闸在（修后） | **0** | 1（只在轨迹带） |
| 闸拆掉（变异） | **3** | 1（先进正文，再被覆盖） |
| 普通答案（反向） | **4**（逐块，未被拦） | 0 |

⇒ 判据两向：计划**一块都不进正文**；答案**照旧逐块**。变异三向在单元层也红过：
闸拆掉（一律转发）/ 只拦计划把答案也拦掉 / 空块也转发。

**仍未达成（逐条具名，不折算成绿）**

1. **「逐字」未达成**：实测是**逐块**（一句回答 4 块）。上游按块流；桥侧若要"逐字"得自己再切块
   （`live-agent` 里 `chunk_chars` 仍在但是死代码）——那是**装饰**取向，需 owner 裁，不在本轮做。
2. **共同 id 仍未做**：答案流与动作响应两条通道没有共同身份，只能靠"收尾覆盖 + 相邻同文去重"兜；
   两条同时到达时的重复/错序风险仍在（既有具名项）。
3. **推理块路径本轮未验**：`[tui-think] = 0`（上游这三轮都没回 `think`）⇒ "思考进 Reasoning 块"不在本轮读数里。

**日落（顺延，不销账）**：`2027-01-31` 复查；届时若"共同 id"仍为空且无重复/错序实测 ⇒ 再议。
本条**不因日落已到而关闭**。

### I.12 焦点落在"本帧不会出现"的节点上（2026-12-11 · 已修 + 判据）

I.10 顺手测到的第二处静默降级。读数（**不需要活链**，端口关着即可）：

```
ANAPHASE_ENDPOINT=http://127.0.0.1:59999 cellrix-cli snapshot --mode stdio --exec target/debug/live-agent
→ 本帧 3 个节点（chat_1 / history / tree_1）· Focus: guarded_1
```

`guarded_1` 是"降级时才出现"的**面板**（`when degraded > 0`，实为 0）⇒ 焦点落在看不见的节点上：
屏上没有焦点框、`Enter` 派发到不存在的落点、`Tab` 从看不见的位置开始走。

**同时发现的第二件事**：这个读数**自己**就是第二份焦点实现——`cli/src/main.rs` 过去写
`focus.rebuild(全部节点 id, None)`，所以它的 `Focus:` 行与 TUI 的实际焦点**不是同一个判据**。
（"仪器读到的是另一个量"这条家族，本季已踩多次；这次是仪器与实现不同源。）

**修法（两处，都是 事实单源）**

1. `ui/src/app/writers.rs`：抽出
   - `focusable_ids(snap)`：类型可聚焦 **且** `cellrix_layout::holds(n, snap.metrics())`（布局用的同一个条件函数）；
   - `focus_decision(snap, user_focus)`：候选集 + 落点的**唯一决议**；
2. `cli snapshot` 改成调用 `focus_decision`（不再自拼候选集）⇒ **读数即 TUI 的判据**。

**判据** `ui/tests/focus_never_lands_on_a_hidden_node.rs`（5 条，CI 常跑）

| 用例 | 杀得掉什么 |
|---|---|
| 条件不成立的**面板**不得拿焦点（无按钮兜底可救） | 去掉条件过滤 ⇒ 红 |
| 条件不成立的**按钮**不得当可激活兜底 | 同上（这条走的是候选集，不是兜底） |
| 条件**成立**时可拿焦点 | 把"带 when 一律排除"写歪 ⇒ 红（M-3 实测红） |
| 没有 `when` ⇒ 行为不变 | 防止把默认行为带偏 |
| 读数与 TUI 同源（结构） | 读数自拼候选集 ⇒ 红（M-4 实测红） |

**一次"变异不红"带来的删码**：我先给"可激活兜底"也加了一道条件过滤，删掉它的变异**没有一条用例能杀**——
因为 `resolve_focus::valid()` 要求落点在候选集内，而候选集已滤过条件 ⇒ 那道过滤是**冗余分支**。
按"能靠结构消灭的不留冗余"，把它删了；现在每道过滤都有能红它的用例（删唯一那道 ⇒ 2 红）。

**修后读数**（同一命令）：`Focus: chat_1`——可见节点，且与 TUI 同一决议。

### I.13 订正 I.10 的一处**我写错的判断**（2026-12-11 · append-only，不改上文）

I.10 的"同时测到的两处静默降级"第 ①条我写成：

> 未绑定/无槽的节点会被布局**塞进 `sidebar`**……**屏上无说明**

**后半句是错的**。实测（把回落 grid 退回旧形、跑真终端读数）：

```
[layout:1 unbound]      ← 状态栏确实打出来了（1 次）；恢复正确 grid 后不再出现
```

`LayoutEngine::assign_nodes_to_slots` 早就在**绑定了但槽位不存在**时 `unbound.push(id)`，
`ui` 侧 `unbound_marker(n)` 也在状态栏画 `[layout:N unbound]`（红色）。所以：

- **落位仍是"猜的"**（TextPanel → `main` → 第一个槽）——这是**设计如此**（`layout/tests` 的
  `a_binding_to_a_missing_slot_is_reported_not_swallowed` 写明「回落行为不变，但"没放对地方"要看得见」）；
- **"猜"这件事本身有标记**，不是静默。

⇒ 我上轮把"落位靠猜"读成了"没有任何说明"，把一个**已具名**的行为写成了缺陷。订正为：**本条不是缺陷**。

**顺手补的那条用例**（原来缺"记名 → 上屏"这一段整链，只有两端的单点覆盖）：

- `a_binding_to_a_missing_slot_is_reported_in_the_status_bar`（正）
- `nothing_unbound_means_no_marker`（反）

变异真跑：状态栏不画标记 ⇒ 正例红；`unbound_marker` 恒 `None` ⇒ 正例红；恒 `Some` ⇒ 反例红。

**还留着的一条真缺口**（I.10 第 ②条，未修）：焦点原先会落在被 `when` 挡下的节点上 —— 那一条已在 I.12 修掉并钉住。

### I.14 `when` 的两个保守方向各钉一条，`MIN_TEXT_WIDTH` 收成唯一字面量（2026-12-11）

**① 条件求值的保守方向**（`layout/src/conditions.rs`，CI 常跑）

`holds()` 有**两个相反方向**的兜底，过去只写在注释里、没有用例：

| 情形 | 方向 | 为什么 |
|---|---|---|
| 算子拼错（`"==="`） | **显示** | 写错不该让人看不见内容 |
| 字段缺失 / metric 非数值 / null | **隐藏** | 宁可少画一个，也不凭缺失当作成立 |

两条都是"声明写歪了"，方向却相反 ⇒ 各自钉一条（另补：六个算子的真值表、`op` 省略默认 `>`）。
变异真跑：未知算子改隐藏 ⇒ 红；字段缺失改显示 ⇒ **2 红**；默认算子改 `>=` ⇒ 红；`!=` 写成 `==` ⇒ 红。

**两条可疑口径只钉现状、不替 owner 裁**（用例名里就写着 `currently`）：

- `value` 写成字符串（`"3"`）⇒ `as_f64()` 取不到 ⇒ 当作 **0**（不报错、也不当作不成立）；
- `when` 本身不是对象（`true` / `"yes"` / `3`）或缺 `field` ⇒ 当作"没声明"⇒ **显示**。

**② 最小可读宽度收成唯一字面量**

那个 `8` 过去在**四处**各写一遍（记录区正文 / 错误行 / 思考块 / 几何参照物）。四处必须一起改，而"一起改"只能靠人记住。
现在 `presentation::MIN_TEXT_WIDTH` 是唯一字面量，参照物与装配侧都读它，并加一条**窄宽**用例把两者钉在一起：

- 变异：只改参照物那一侧 ⇒ 红（宽屏用例抓不到的那条路径）；
- **不钉**常量的取值：改常量会让两侧同步变、形态不变 ⇒ 仍绿。那是可调参数，钉它会变成"调参即红"的噪音。

### I.15 「条件已死」与「隐藏」分开报（2026-12-11 · 已修 + 判据 + 一处跨仓读数）

`conditions::holds` 对**字段缺失**保守返回不成立（"宁可少画一个"）。方向没错，副作用是：
**"条件暂时不成立"与"字段名写错/上游改名"在屏上完全一样**——面板永远不在，且没有任何东西说它为什么不在。
这与"跳过必须被计数"同族，所以补一个具名读数：

- `dead_conditions(snap)`：`when.field` 在 `metrics` 里**根本不存在**的节点；
- 状态栏 `[when:N dead]`（红色，紧跟 `[layout:N unbound]`）；
- **与隐藏分开**：字段在、条件不成立 ⇒ 隐藏（`[nodes:hidden N]` 说的就是它）；字段不在 ⇒ 条件已死。

**判据**（4 条 + 1 条端到端）
- `a_condition_on_a_missing_metric_is_reported_as_dead`（正）· `a_condition_that_is_merely_false_is_not_dead`（反）
- `a_condition_on_a_missing_metric_shows_in_the_status_bar`（整链上屏）
- 变异真跑：凡 `when` 都算死 ⇒ 2 红；永不报死 ⇒ 单元 1 红 + 端到端 1 红；状态栏不画 ⇒ 端到端红。

**真链读数**（120×34）：`[when:` 0 次 · `[layout:` 0 次——当前三个条件（`ledger_entries` / `episode_step` /
`ecosystem_down`）的字段都在 `metrics` 里，**没有假阳性**。

#### 顺带的跨仓读数（只读，未改，提议权）

拉了一次**真链投影**（`GET :50061/v1/agent/snapshot`）：

```
metrics = { ecosystem_down: 0, ecosystem_total: 4, ecosystem_up: 4, episode_step: 0, ledger_entries: 1 }
when 使用者 = ledger(ledger_entries>0) · episode(episode_step>0) · ecosystem(ecosystem_down>0)
```

对照 `anaphase-helix/tests/metrics_are_read_or_named.rs`：

1. 它的 `UNREAD` 只登记 `ecosystem_up` / `ecosystem_total`（"等 `when` 的第一个使用者"）——与路线图的"剩 2"一致；
2. 但**真链多产出一个键 `ecosystem_down`**，而它已被 `when` 读、**不在** `UNREAD` 里。该门能过，是因为它的
   `produced` 来自 **Noop 适配器夹具**（`project_snapshot(&agent().capture())`），夹具里不产出 `ecosystem_down`
   ⇒ 门看不到真链的键。"量具与被检对象不同形"这一族。
3. ⇒ 两条给 owner 的事实：**a)** 门的 produced 集合与真链不同形，建议它从真链投影取（或显式声明夹具口径）；
   **b)** `ecosystem_up/total` 目前被**内容携带**（ecosystem 面板 `{"total":4,"up":4}`，条件成立时可见）
   但**不被判定**——"消费"的定义（`when.field` vs 内容展示）是 owner 的口径选择，本仓不改、不猜。

### I.16 `[when:N dead(字段名)]`：标记带出"哪个名字错了"（2026-12-11）

I.15 的标记只给**条数**，而修复动作需要那个名字——否则还得开调试跑一遍才能知道是哪个字段。
现在：`[when:N dead(<树序第一个死字段>)]`。只带第一个（状态栏不是日志），计数仍如实。

**判据**（`focus_never_lands_on_a_hidden_node.rs` 追加 1 条，另 2 条随返回类型一起收紧）
- 单条：标记里必须出现那个字段名（`(ecosystem_dowm)`——故意拼错的那个）；
- 多条：计数 2、名字取**树序第一条**（不许挑、不许省计数）；
- 端到端：状态栏必须出现 `[when:1 dead(no_such_metric)]`。

变异真跑：标记不带名字 ⇒ 2 红 + 端到端红；名字取树序最后一条 ⇒ 红；计数恒 1 ⇒ 红。

### I.17 两个标记不许说同一个节点；顺带被它抓出**两处夹具自相矛盾**（2026-12-11）

**① 分区**：`holds` 对字段缺失返回不成立 ⇒ 死条件节点**同时**进 `hidden_nodes` 与 `dead_conditions`，
于是状态栏用两个标记说同一个节点（`[nodes:hidden 1]` + `[when:1 dead(f)]`），读者算不出"到底几个面没出现"。
新增 `condition_partition(hidden, dead) -> (正常隐藏, 条件已死)`：`hidden` 只数「字段在、条件不成立」，
两者之和 = 本帧没出现的条件节点（可对账）。变异：不分区 ⇒ 单元红 + 端到端红（屏上同时出现两个标记，原文已留档）；
多减一条 ⇒ 红。真链读数（120×34）：`[nodes:hidden 2]` · `[when:` 0 次 · `[layout:` 0 次
—— 与投影一致：3 个条件节点，`ledger_entries=1` 那条成立（上屏），另 2 条字段在但不成立（隐藏）。

**② 新标记立刻抓出两处"声明了条件、却不提供被判字段"的夹具**

| 位置 | 症状 | 修 |
|---|---|---|
| `live-agent` 回落快照 | `guarded_1` 声明 `when degraded > 0`，metrics 只有 `{fixture:true}` ⇒ 条件**永远是死的**，`GUARDED-PANEL-MARKER` 永不可能出现 | metrics 补 `degraded`（+ `CELLRIX_FIXTURE_DEGRADED` 开关） |
| `render_on_demand_tests` 的隐藏用例 | 同形：`when skipped > 0` 而 metrics 是 `Null` | 夹具补 `{"skipped": 0}` |

⇒ 两处都说明：**`[nodes:hidden N]` 过去会把"死条件"也算作"隐藏"**，读起来像"等着状态变化"，其实是声明写错了。
夹具补上字段后，`when` 的两向都能在**进程级**复现：新增
`a_condition_that_holds_puts_the_panel_on_screen`（`CELLRIX_FIXTURE_DEGRADED=1` ⇒ 面板必须上屏、
且不得再报隐藏 1），与既有的"挡下"用例成对。

**③ 一个咬了三次的坑收成一个函数**：`cargo test -p cellrix-cli` **不重建兄弟包的二进制**——
本轮第三次撞上（改完夹具跑用例，跑的是旧 `mock-agent`/`live-agent`，于是"变异不红"被读成"判据没用"）。
现在 `cli/tests/common/mod.rs::fresh_binary(pkg)`：不存在**或**源码比二进制新就编一次，编不出来 panic。
三个用例（夹具几何 / 回落记录面板 / 条件上屏）共用。

### I.18 「声明差分」与「落位状态」本就分开——本轮把它钉住（2026-12-11 · 无产品代码改动）

`[nodes:+a -b]` 的输入是 `snap.semantic_tree()` 的**全部声明 id**，所以条件翻转（节点还在树里、只是本帧不画）
**不会**产生 `-b`；"被挡下"由 `[nodes:hidden N]` / `[when:N dead(f)]` 单独说。也就是说这条**本来就对**，
本轮不改产品代码，只把不变式钉住。

**量具说明（诚实）**：本想用进程级帧差直接证，但该 harness 会**并帧**——实测 4 个快照只画出 **2 帧**，
帧级断言抓不到中间那一帧。于是分两步钉：

1. **纯函数层** `a_condition_flip_does_not_change_the_declared_set`：条件翻转前后声明集合相等、
   条件确实翻过来了（否则测的是个不变的东西）、`node_diff` 必须给 `(0,0)`；
   并补**反向**（真加 ⇒ `+1`、真删 ⇒ `-1`）——第一版只写了 `(0,0)`，于是"差分恒 0"的变异**报绿**，补上才红。
2. **结构层** `the_diff_input_is_the_declared_tree_not_the_drawn_one`：差分输入必须直接取声明树，
   块内不得出现 `holds(`（那等于"只数会出现的节点"）。

变异真跑：差分按条件过滤 ⇒ 结构判据红；差分恒 0 ⇒ 纯函数判据红。

**一个自己的失误被仓里的门当场抓住**：结构判据里我先写 `&app_src[start..start+900]`、
再改 `&app_src[start..].chars()`——两次都在**对文本按字节切**，`no_byte_slices_on_text` 报红（它是对的：
中文上会 panic）。最终改成按行取窗、用迭代器，不留可被误读的形状。

**同时记一条判据的边界（未改）**：该门的匹配是**文本模式**，分不清"对 `str` 切片"与"对 `Vec<&str>` 取区间"，
所以 `lines[start..]` 这种合法取窗也会被它报红。本轮按"改写法、不改判据"处理；若以后频繁误伤，
再议是否给它加"仅 `str` 变量"的类型线索（属 ② 口径）。

### I.19 Ctrl+B 收起侧栏：**没有痕迹**，而且它的 4 个节点被报成"落空"（2026-12-11 · 已修 + 判据）

真终端读数（120×34，`live-agent`，按 `\x02`）带出两件事：

```
按 Ctrl+B 后：屏上 'Cognitive' 0 次（侧栏确实收起了）
状态栏：      [src:live] [nodes:hidden 2] **[layout:4 unbound]**     ← 没有一句话说"侧栏是你按掉的"
```

1. **状态不可见**：`Ctrl+B` 走"直接不声明该区"（与断点隐藏同一条通路），而状态栏只报**断点**隐藏的 zone
   （`[zones:…]`）⇒ 用户看到侧栏不见，既不知道是自己按的，也不知道怎么恢复（图例里也没有 `^B`）。
   → 新增 `[sidebar:hidden ^B]`：**状态 + 恢复键**在同一处。
2. **把"你按了一下"读成"有声明写错了"**：区被去掉后，绑到它的节点自然"绑定落空"，
   而 `[layout:N unbound]`（红色）的含义正是"有绑定指不到地方 = 配置错误"。
   → 新增 `unbound_caused_by_hidden_zones(snap, hidden_zones, unbound)`：**故意隐藏的区**下辖的落空不计；
   真故障（槽位从来没声明过）照旧计。

**修后同一按键的真终端读数**：`[sidebar:hidden ^B]` 出现 · `[layout:` **不再出现** · 侧栏确实收起。

**判据**（3 条，另 1 条既有用例扩了两向）
- `the_sidebar_marker_carries_the_key_to_bring_it_back`（标记必须带 `^B`）
- `a_manually_hidden_sidebar_is_reported_in_the_status_bar`（收起 ⇒ 出现、显示 ⇒ 不出现；**且两种状态下 `[layout:` 都不得出现**）
- `unbound_caused_by_an_intentional_hide_is_not_a_fault`（预期落空不计、真故障仍计、没隐藏区时不算预期）
- 变异：不扣预期 ⇒ 端到端红（屏上原文：`[sidebar:hidden ^B] … [layout:1 unbound]` 同时出现）；全算预期 ⇒ 纯函数红；标记不带键位 ⇒ 红。

**又一次"夹具没走到那条路"**：这条端到端用例第一版用的是 harness 默认 manifest（**没有 grid**，隐式 main/bottom），
于是绑到 `sidebar` 的节点**无论收不收起都算落空**，用例因此对"不扣预期"的变异报绿。给测试装上含 `sidebar` 区的
grid 之后才红。⇒ 第四次同类：**夹具不经过那条路径时，判据红不了**。

**还有一次自己的设备陈旧**：我先 `cargo build -p cellrix-ui` 再跑 `target/debug/cellrix-cli`——
CLI 二进制里嵌的是旧 UI ⇒ 真终端读数一度显示"标记没出现"。`fresh_binary` 只覆盖兄弟包，
**CLI 自己也要重建**（这是驱动者的纪律，不是判据能兜的）。

### I.20 断点隐藏的区也不该算故障；"故意隐藏"收成每帧一次（2026-12-11）

I.19 修的是"人按掉的侧栏"，但同一缺陷在**断点**路径上有残留：`adapt_manifest` 用的隐藏表是
「断点隐藏 + Ctrl+B」，而"落空归因"只认硬编码的 `["sidebar"]` ⇒ **Tiny 档还会隐藏 `trajectory`**，
绑到它的节点被报成 `[layout:N unbound]`（红色 = 配置错误）。

**修法（事实单源）**：每帧在视图分支之前算一次
`frame_hidden = effective_hidden(bp, force_all) + sidebar(若 Ctrl+B)`，然后
- `adapt_manifest` 用它（布局真的去掉这些区）；
- 「落空归因」也用它（同源判断"这个落空是不是我们自己造成的"）；
- `[zones:…]` 只报**断点**那一份（`bp_hidden`），人按掉的由 `[sidebar:hidden ^B]` 说——不重复登记。

**判据** `a_breakpoint_hidden_zone_is_not_a_fault`（100×12 ⇒ 断点 Tiny）
- `[zones:sidebar,trajectory]` 必须在（断点隐藏要报）；
- `[layout:1 unbound]`（只有真故障那条）必须在；`[layout:2 unbound]` 必须不在。

变异真跑：归因退回只认 `sidebar` ⇒ 红（屏上原文：`[zones:sidebar,trajectory] … [layout:2 unbound]`）；
`zones_note` 不报 ⇒ 红。

**顺带测到、本轮不修（入队）**：30 列时状态栏会把标记**截到字中间**——`[zones:sidebar,t`。
半截 token 比不显示更坏（它读起来像另一个区）。⇒ 下一格：状态栏的**宽度预算与标记优先级**
（整条标记才画、放不下就具名丢弃，而不是切开）。这条与既有注释里"`[think:41 块]` 被挤出可见区"同一族。

### I.21 状态栏不许出现**半截标记**；放不下就具名丢弃（2026-12-11 · 已修 + 判据）

I.20 末尾测到的读数（30 列、Tiny 档）：

```
第 1 行： anaphase ○ tuck ○ mind ○
第 2 行： [nodes:+2 -0] [zones:sidebar,t      ← 硬裁在字中间
```

`split_spans_at_width` 只处理"第 1 行放不下 ⇒ 挪第 2 行"；**第 2 行也放不下时**由 `Paragraph` 硬裁
⇒ 终端上是半个 token。半截标记比不显示更坏：`[zones:sidebar,t` 读起来像**另一个**区名。

**修法**：`presentation::pack_rows(widths, limit, rows)` —— 只放**整条**；丢弃则末行具名 `[+N] `，
并**先给标记让位**（回收整条，不切半条）。打包器自己的判据 3 条（整条/让位/不丢）。

**判据** `the_status_bar_never_shows_half_a_marker`（两向）
- 窄屏 30×12：每行 `[` 与 `]` **必须配平**（不存在半截），且必须出现 `[+N` 丢弃标记；
- 宽屏 120×30：**不得**出现 `[+`，且 `[src:live]`/`[layout:1 unbound]`/`[confirm:accept]` 齐全。

变异真跑：退回两行硬裁 ⇒ 红（原文：`第 11 行出现半截标记（[ 2 个 / ] 1 个）：[nodes:+1 -0] [zones:sidebar,t`）；
不画丢弃标记 ⇒ 红（"放不下的必须具名，不许静默消失"）；打包器不限宽 ⇒ 红。

**量具说明**：这条读数用的是**进程内最后一帧的单元格**（真实布局 + 真实状态栏代码，按单元格切行，
不按 char 数——宽字符占两格）。真 pty 的字节流无法在不装终端模拟器的前提下按行归位，故不冒充。

### I.22 状态栏的**优先级**：三类必须活；死函数一并删（2026-12-11）

I.21 让"放不下就具名丢弃"成立，但**丢弃顺序是默认的（先丢后面）**——于是 `[src:live]`（我在跑哪条链）
和 `[layout:…]`（故障）可能与 `[think:9]` 一样被丢。窄屏下要保的三类：

| 前缀 | 为什么必须活 |
|---|---|
| `[src:` | **我在跑哪条链**——本季两次假绿都源于把它读错 |
| `[layout:` / `[when:` | **故障类**：丢了它等于把错误藏起来 |
| `[confirm:` / `[frame:` | **人确认落点**：操作回执，丢了用户不知道按键生效了 |

其余（`[nodes:±]` / `[zones:]` / `[sidebar:hidden]` / `[nodes:hidden]` / `[think:]` / `[session:]` / SENSORS）可丢，
丢弃数由 `[+N]` 如实给出、且都能从别处重取。

**判据**
- 纯函数 3 条：三族名单（正反各一串）；窄屏（30 列）只保必须活、可丢的被丢且计数如实；宽屏一条不丢；
- 端到端：30×12 下 `[src:live]` / `[layout:1 unbound]` / `[confirm:accept]` **必须仍在**，且仍有 `[+N]`。

变异真跑：去掉优先级 ⇒ 红（"窄屏下必须保住 `[src:live]`"）；一律必须活 ⇒ 红（挤不下就丢必须活的）；
端到端忽略优先级 ⇒ 红。

**顺手删掉的死函数**：`split_spans_at_width`（`pack_rows` 取代后**全仓零调用**）。
按"代码是负债"，连同它那条只为自己存在的用例一起删；文档里改成"旧做法"的措辞，不留对已删符号的引用。

### I.23 一个"会撒谎的配置"：`layout_limits_from_env()` 没有调用方（2026-12-11 · 已接上）

`presentation::layout_limits_from_env()` 一直存在：读 5 个环境变量、夹紧、带"非法值要具名"的 notes，
还有自己的单元判据。**但全仓没有一个生产调用方**——绘制路径三处都写 `LayoutLimits::default()`
⇒ `CELLRIX_STATUS_ROWS` / `CELLRIX_PROCESS_MAX_ROWS` / `CELLRIX_THINK_KEEP_CHARS` /
`CELLRIX_CONV_MIN_PCT` / `CELLRIX_THINK_SUMMARY_CHARS` **读得到、改了没效果**。
这与"仪器不在树上"同族：**配置在、解析在、判据在，就是没接**。

**改法**：`App` 增一个 `limits` 字段，启动时解析一次（非法值 `eprintln!` 说出来），三处改读 `self.limits`。
`p0a` 枚举的是 `SemanticSnapshot/SemanticNode/AppState/HashContext`，不含 `App` ⇒ 不需新增域归类。

**判据**（两向，都是"改了设置 ⇒ 屏上/状态里真的变"）

| 用例 | 变异（真跑） |
|---|---|
| `the_status_rows_setting_actually_reaches_the_status_bar`（60 列：2 行两样都在；1 行 ⇒ 读数放不下、必须 `[+N]`） | 状态栏改回读 `default()` ⇒ **红** |
| `the_think_keep_setting_reaches_the_truncation`（keep=10 ⇒ 尾迹 10 字；4000 ⇒ 30 字全留） | 思考上限改回读 `default()` ⇒ **红** |

**仍未被判据覆盖的一处**（如实记）：`process_max_rows` 也接到了（传进 `ChatUiState.thinking_max_rows`），
但没有用例钉"改了它 ⇒ 展开的过程块行数变"。这一条列为下一格。

**顺带一条测量纪律**：这条用例第一版用 90 列，两向都以为"1 行放不下读数"——**实测 1 行装得下**，
断言因此失败。换成 60 列才有可观测差别。**"我以为放不下"不是读数**。

### I.24 三处配置都有判据了：`process_max_rows` 补上（2026-12-11）

I.23 留下的口子：`process_max_rows` 接上了却没有判据钉"改了它 ⇒ 展开的过程块行数变"。

**判据** `the_process_max_rows_setting_reaches_the_expanded_thinking_block`（两向）
- 设 2 ⇒ 屏上**只出现前 2 行**思考（5 行喂进去），且必须出现「…5 行」提示（不静默截断）；
- 设默认 6 ⇒ 出现**多于 2 行**（证明这条判据测到了差别）。

变异真跑：把这一处改回 `LayoutLimits::default()` ⇒ 红；恒设 1 行 ⇒ 红。
⇒ 至此 I.23 的三处消费点**各有能红的判据**（`status_rows` / `think_keep_chars` / `process_max_rows`）。

**又一次"夹具没走到那条路"**（本会话第五次，记下来当纪律）：第一版喂了 5 行思考却读到 **0 行**——
因为 harness 的 `test_app()` manifest 没有 grid，快照里也没有 `id=history` 的节点
⇒ 渲染器**不走记录面板分支**，思考块根本没画。把节点 id 改成 `history` 后才读到东西。
**读数前先确认"我测的东西真的被画了"**——这次的 0 行是"没画"，不是"没生效"。

### I.25 `think_summary_chars` 接进控件；`conversation_min_pct` 仍是一个死旋钮（2026-12-11）

I.23 之后还剩两个"解析了、存下了、没人用"的值：

| 值 | 现状 | 本轮处置 |
|---|---|---|
| `CELLRIX_THINK_SUMMARY_CHARS` | 折叠摘要的截断用隐式的 `宽度 − 12`，与配置无关 | **接上**：`cap = min(宽度 − 12, 配置值)`（宽度决定放得下多少，配置决定最多信多少），`ChatUiState` 增字段、`App` 传入 |
| `CELLRIX_CONV_MIN_PCT` | **全仓零消费点**（连测试都没用） | **不动，具名待裁**（见下） |

**判据** `ui/tests/think_summary_cap_comes_from_the_setting.rs`（3 条）
- 上限 8 ⇒ 摘要 ≤8 字且带省略号；上限 96 ⇒ 同一句话完整显示（两向）；
- 结构判据：`App` 必须把 `limits.think_summary_chars` **传进** `ChatUiState`（"接到了"不能只到 `App` 为止）。

变异真跑：控件不读配置 ⇒ 红；恒 1 字 ⇒ 两向都红；app 不传 ⇒ 结构判据红。

**为什么在 widget 层测**：只有"已完成的轮"才走折叠态（`completed_turn`），"当前这一轮"走展开态
（行数由 `process_max_rows` 管）。进程级造"两轮"要把 driver/helix 的交替也造出来，
等于把这条判据绑在别的机制上。**第一版我就在进程级测，读到"没截断"——那是走了展开态，不是配置没生效**
（本会话第五次同类：先确认"我测的路径真的走了"）。

**待裁（②）**：`conversation_min_pct` 语义不明——它是"客户端对 agent 声明比例的校验口径"，
还是"客户端可覆盖的比例"？前者应出现在判据里（现在没有），后者应进布局约束（现在也没有）。
**现状是第三种：它在、没人用。** 我不猜，留给 owner 裁；裁完要么接进布局、要么从 env 面删掉。

### I.26 配置写坏了必须**上屏**（2026-12-11 · 已修 + 判据）

I.23 把配置接上了，但**非法值**仍只 `eprintln!` 一行：全屏 TUI 下第一帧就把它盖掉
⇒ 用户改了 `CELLRIX_*` 却"什么都没变"，与"代码不认这个变量"在屏上**完全一样**。

**改法**：`App` 增 `cfg_notes`（`layout_limits_from_env()` 的 notes），状态栏画 `[cfg:N bad]`，
并把它列进 `is_must_keep` ⇒ 窄屏丢弃时也不许丢（配置写坏不能因为屏窄就看不见）。
注：`eprintln` 保留（日志仍要留痕），上屏是**补**不是替换。

**判据**
- 端到端（3 向）：有 notes ⇒ `[cfg:1 bad]` 在；无 notes ⇒ 不在（不许常驻）；**30 列窄屏下也必须在**（必活类）；
- 纯函数：`cfg_note_marker(0) == None`、`n>0 ⇒ "[cfg:N bad] "`，且 `is_must_keep("[cfg:1 bad] ")` 为真。

变异真跑：永不报 ⇒ 红；恒报 ⇒ 端到端与纯函数都红；把 `[cfg:` 从必活类去掉 ⇒ 窄屏那条红。

### I.27 `[cfg:N bad(键名)]`：上屏升到**真终端**，并把名字带出来（2026-12-11）

**真终端读数**（110×30，`CELLRIX_STATUS_ROWS=abc`，驱动 `live-agent`）：

```
真终端：`[cfg:` 出现 1 次 · 首个标记原文 = [cfg:1 bad(STATUS_ROWS)] · stderr 配置行 1 次
```

stderr 那一行**只出现一次**、随即被第一帧盖掉——这正是"改了没变"的成因；上屏的标记才是可读的那个。

**本轮两件**
1. I.26 只在进程内读过，这条补**真终端**读数（ASCII 标记，可直接数；不涉及宽字符）。
2. 标记**带出第一项的名字**（同 I.16 的 `[when:dead(field)]` 形状）：`notes` 里取
   `KEY=value …` 的 `KEY`，去掉 `CELLRIX_` 前缀省宽度 ⇒ `[cfg:1 bad(STATUS_ROWS)]`。
   **取不到名字就只报条数**（`[cfg:1 bad]`），不编造。

**判据**（纯函数 + 端到端各两向）
- 纯函数：`n=0 ⇒ None`；两条 notes ⇒ `[cfg:2 bad(STATUS_ROWS)] `（计数取 2、名字取第一项、去前缀）；
  **没有等号的说明 ⇒ 只报条数**；`cfg_note_key` 认不出 ⇒ `None`（不编造）。
- 端到端：非法配置 ⇒ 出现且**含键名**；无配置 ⇒ 不出现；30 列窄屏 ⇒ 仍出现（必活类）。

变异真跑：不带名字 ⇒ 纯函数红 + 端到端红；认不出也编一个 ⇒ 红；不去 `CELLRIX_` 前缀 ⇒ 红。

### I.28 必活类清单本身被钉住（2026-12-11 · 名单不再只活在注释里）

`is_must_keep` 的三族 + `[cfg:` 一直只写在注释里：**顺手删一族不会有任何东西红**，
而窄屏下"最该看见的读数"就这么静默消失了。两条判据：

1. **行为**：声明的族逐个必须判为必活；一长串"近似但不等"的前缀必须判为可丢——
   包括**含某族前缀但不以它开头**的畸形标记（`"[x [src:]"`），钉住"族名是**前缀**、不是任意位置出现"。
2. **结构**：从 `is_must_keep` 的源码里取出前缀字面量集合，与本文档清单**逐项相等**；
   多一族/少一族都红（提示"要么故意扩缩并同步文档，要么手滑"）。按**行**取窗，不对文本做字节切片。

变异真跑：删掉 `[cfg:` ⇒ 行为判据 + 结构判据双红；多塞一个 `[zzz:` ⇒ 结构判据红；
把 `starts_with` 改成模糊匹配 ⇒ 行为判据红（**这一条是第一版没有的**：我最初的近似清单里没有
"含前缀但不以它开头"的样本，模糊匹配变异因此报绿——补上样本才红）。

### I.29 必活类互相挤时，**丢的是哪一族**必须说出来（2026-12-11 · 真终端读数带出）

**真终端读数（先有读数，再改）**：30×12 + `CELLRIX_STATUS_ROWS=abc`（一个真故障）：

```
[+ 出现 1 次 · 标记 = [+12]        ← 12 条被丢，其中**包含那个配置故障**
[cfg: 出现 0 次                     ← 故障没上屏，而 `[+12]` 一个字没提它
```

即：**必活类之间也会互相挤**，挤掉时只报条数 ⇒ "有故障没显示"被藏进一个数字里。
（这正是 I.22 里我具名预留的那个口子，现在有了真终端证据。）

**改法**：`pack_status` 多返回 **被挤掉的必活族标签**（`src/layout/when/confirm/frame/cfg`），
状态栏渲染成 `[+N lost:cfg]`。
**顺序即优先级**：按声明顺序装，后登记的必活类先被丢（当前 `[confirm:…]` 在最后）——这不是"挑谁丢"，是顺序。

**修后同一命令的真终端读数**

```
[+ 出现 1 次 · 标记 = [+12 lost:cfg]     ← 现在说出了"丢的是配置故障"
```

**判据**（3 条纯函数 + 原有端到端）
- 三条必活刚好塞满 2×30、加第四条才挤 ⇒ 丢失清单必须**等于那一族**（`["confirm"]`）；
- 全都放得下 ⇒ 丢失清单必须为空（不许常驻）；
- 每个必活族都有短标签，非必活没有。

变异真跑：永不报丢失 ⇒ 红；**标签写死成 `src`** ⇒ 红——这条第一版**报绿**，因为我当时只断言
"属于必活集合"，而 `src` 也在集合里。改成断言**具体那一族**后才红。

### I.30 删掉两个**从未被编译**的文件（`ui/src/tui/`，2026-12-11）

做"读数有没有人消费"的普查时顺手扫到：`ui/src/` 下有 **17 个顶层项**，`lib.rs` 只声明了其中 14 个
——`ui/src/tui/` 整个目录**没有任何 `mod tui;`**，两个文件（38 行）**从来没进过编译**：
编译器看不见它们，测试碰不到它们，但它们长得像活的代码。

| 文件 | 内容 | 现役对应物 |
|---|---|---|
| `tui/mouse.rs` | `copy_selected_node_content`（arboard 复制 node 的 `content.text`） | `app/handler.rs:553` 的复制路径（带列计数回执、有判据） |
| `tui/widgets/action_button.rs` | `render_action_button`，**硬编码旧色板** `0x5B5FC7 / 0x71717A / 0xE4E4E7` | `widgets/action_button`-族走 `theme` 令牌（ADR-0015） |

第二行是关键：那三个十六进制值正是腐烂登记 **5.6「旧色板第二真源」** 的成员。
一份**没编译、没人能调、但能被下一个人复制走**的旧色板，比"已腐但仍被引用"更危险——
它不会在任何门里红，因为门扫的是编译进去的代码。

**判据（可复现，不需要新工具）**

```
grep -rn "mod tui" ui/src | wc -l      # 0 ⇒ 目录没有被声明
grep -rn '#\[path' ui/src             # 只有两个测试模块，不含 tui/
```

⇒ 处置：**删除**（`git rm -r ui/src/tui`）。行为零变化（本来就没编译），`cargo test --all-features` 前后同为 80 个目标全绿。
要找回：按提交信息 `ui/src/tui: never compiled, superseded, and carrying the retired palette` 取回。

**没做的事（具名）**：`ui` crate 顶层仍是 `#![allow(dead_code)]`（"保留库"是**已声明的政策**，本季不撤）。
但"**没编译的死文件**"与"**编译进来的保留 API**"不是一回事：前者连 lint 都到不了，
所以本轮只清前者；后者要不要收，属 ②。

### I.31 用编译器当量具：`ui` 只剩 0 个死函数；顺带一份"字面色值"读数（2026-12-11）

I.30 之后我想把"没人消费的读数"扫干净，于是先用**自己写的正则普查**数了一遍：210 个"零调用 fn"。
**那份清单是噪的**——绝大多数是 `#[test]`（正则把测试名当函数），还有几个是**函数值**用法
（例如 `dead_conditions` 被 `map(dead_conditions)` 传进去，正则只找 `name(`）。
⇒ 换成权威量具：**临时**把 `lib.rs` 的 `#![allow(dead_code)]` 改成 `warn` 编译一次。

```
改之前：dead_code 警告 = 1（`tentacle_widget::plugin_status_color`）
删之后：dead_code 警告 = 0
```

那个函数是 Material 色板的私有 helper（`#4CAF50` 一族），**没有任何调用方** ⇒ 删除。
（`lib.rs` 已复原为 `#![allow(dead_code)]`——"保留库"是已声明的政策，本季不撤。）

**顺手量到的一件事（登记为门候选，**未接线**）**：生产 `ui` 代码里的**字面色值 63 处**，分布：

| 文件 | 处数 |
|---|---|
| `widgets/tentacle_widget.rs` | 40（删掉那 5 处后 35） |
| `app.rs` | 7 |
| `renderer.rs` | 6 |
| `widgets/mod.rs` | 4 |
| `widgets/anaphase_widget.rs` | 3 |
| `grid.rs` | 3 |

对照 `ADR-0015` D11（画只 `var()`/令牌）与腐烂登记 5.6「旧色板第二真源」：**D11 在 TUI 侧没有机器判据**
（`hardcode_census.js` 只看 URL/路径/超时/端口/容量，不看颜色；`regex_census.js` 只看正则用法）。
⇒ 候选判据形状：**令牌之外出现字面色值 ⇒ 红**，与 5.6 同族、与 D11 同形。
**今天不接线**：一接就是 63 处立刻红（"接线即永久红"正是词汇表门当时被 owner 拦下的原因）。
基线怎么定（一次性清零 / 零状态 / 只判新增）属 **②**，留给 owner。

**量具纪律（本轮第 N 次）**：先用自造正则 → 210 条噪清单；换编译器 → 1 条真清单。
**能问编译器就别写正则**。

### I.32 编译警告清零 + 接线成红门；清的过程中抓到**一个真 bug**（2026-12-11）

I.31 把编译器当量具之后，顺手把 `--all-features` 下的**8 条 warning** 全清了（`ui` 2 条、`live-agent` 6 条），
然后把它接成一条红门：**`cargo build --workspace --all-features` 出现任一 `warning:` ⇒ 红**（零状态）。

**清的过程中抓到真 bug**：`live-agent` 有一条 `value assigned to unreachable_streak is never read`。
追下去发现——`unreachable_streak` 是 `answer()` 里的**局部量**，每轮进来都归零
⇒ "**连续 3 次不可达 ⇒ 升级成 `✗` 错误色**"那条设计**永远不可能触发**（前两轮的静默没问题，第三轮永远到不了）。
编译器早就在喊，而它被淹在噪音里。

- 修法：把计数搬到**跨轮**的共享槽（`streak_slot: Arc<Mutex<u32>>`，与既有的 plan/model/job 槽同族），成功一次归零仍保留；
- 其余 7 条：不必要的 `mut`（2）· 循环后的不可达表达式（1）· 未用参数（2，改 `_plan`/`_tools`）·
  两个**死函数**（`chunk_chars`、`tool_tags`——前者是"逐字流"的遗留实现，P3 里已具名"仍在但是死代码"）· 一个占位闭包（1）。

**判据**（CI 一步，零状态）
```
cargo build --workspace --all-features 2>&1 | grep -c '^warning:'   # 必须为 0
```
变异真跑：往 `ui/src/energy.rs` 塞一个未用变量 ⇒ **判定红**（`ui/src/energy.rs:34 unused variable`）；撤掉 ⇒ 绿。

**接线第一天就被 CI 打回，且打回得对**：第一版用 `grep '^warning:'`，本机绿、CI 红。
原因是 `cargo build` 的 stderr 混着**依赖与 build script** 的警告——macOS 上一条都没有，
Linux CI 上却是另一组依赖被编译 ⇒ 同一个 grep 两边结论不同，**把环境差异读成代码退化**。
⇒ 改成 `tools/warnings_gate.py`：按 `--message-format=json` 逐条过滤，只判**本工作区**的
`compiler-message`；依赖警告只报数（并打印 `rustc --version`，让 CI 日志自己说明环境）。
本地 1.98.1 与 1.99.0 **都是 0 条**（两个工具链都实测过）。

**具名局限（不许当成"死代码也被守住了"）**：`ui` crate 仍是 `#![allow(dead_code)]` + `#![allow(unused_imports)]`
⇒ 这两类**不在本门覆盖面内**（我的第一次变异正是"加一个死函数"，结果 0 warning —— 变异没生效，不是判据没用）。
要覆盖它们，得先把"保留库"这条政策收掉，属 ②。

### I.33 跨轮计数修好之后**把判据钉上**（2026-12-11）

I.32 修了 `unreachable_streak` 每轮归零（升级提示永远触发不了）。修完必须钉住——否则下一次重构
又会把它变回局部量，而编译器那声警告已经变成"零警告"了。

**抽出纯函数 + 两条判据**

```rust
fn unreachable_notice(streak: u32) -> Option<String>   // 0 ⇒ None · 1–2 ⇒ 低干扰 · ≥3 ⇒ ✗ 错误色
```

- `the_unreachable_notice_escalates_on_the_third_round`：0 不说；1–2 **不得带 `✗`** 且轮数如实；
  3/4/9 **必须带 `✗`** 且轮数如实；
- `the_streak_is_not_a_per_turn_local_again`（结构）：源码里不得再出现"每轮归零的局部量"那种写法，
  且计数必须在共享槽的参数上。

**变异真跑**：阈值改 99 ⇒ 红；改成"前两轮静默" ⇒ 红；**同义重写（等价写法）⇒ 仍绿**
（确认判据测的是行为，不是某个写法）。

**又一次量具自证**：结构判据第一版写的是 `!src.contains("let mut unreachable_streak")` ——
**断言匹配到了测试自己**（那串字面量就在本文件里）⇒ 恒假。改成按片段拼 needle
（`["let mut ", "unreachable", "_streak"].concat()`）后才绿。**自指的判据要先问"它会不会匹配到自己"。**

### I.34 退化路径第一次有**端到端**判据：假上游 + 事件流（2026-12-11）

I.33 只钉了纯函数与结构；"跨轮累加"和"成功归零"这两件**行为**没有判据。本轮补上——
而且不需要真链：**起一个本地假上游**（只用标准库 TCP），按脚本回。

```
第 1 次 /v1/agent/snapshot ⇒ 200（于是 real_chain 成立）
第 2/3/4 次 ⇒ 500（连续抖动三轮）· 第 5 次 ⇒ 200（恢复）· 再往后 ⇒ 500
/v1/chat ⇒ 永远 200（两行 SSE: delta + reply），保证每轮都能走完
```

**读数（事件流，不是终端字节流 ⇒ 可以直接断言中文）**

```
收到的系统提示（按时间顺序）：
  "上游重试中（连续 1 轮不可达）"
  "上游重试中（连续 2 轮不可达）"
  "✗ 上游暂不可达（连续 3 轮）"        ← 第 3 轮升级
  "上游重试中（连续 1 轮不可达）"      ← 中途恢复过一次 ⇒ 归零重计（不归零这里会是 4）
```

**变异真跑（每条都只杀一个假设）**

| 变异 | 观测到的序列 | 结果 |
|---|---|---|
| 计数退回**每轮归零的局部量** | 四条全是"连续 1" | 红（正是修掉的那个 bug 被复现） |
| 成功**不归零** | 第 4 条变成"✗ 连续 4" | 红 |
| 阈值改成 2 就升级 | 第 2 条已经带 `✗` | 红 |

**一条自己踩的坑**：收集器第一版按"已有 + 1 条"等下一个提示，结果每轮拿到的新提示**替换**掉了上一轮那份，
最后只看到一条、还以为是产品没发。改成"每轮排空 1.5s 并**追加**"才对。
⇒ 判据要**累积**观测，不能"等到 N 条就覆盖"。

### I.35 计划闸的**接线**也有端到端判据了；顺带修掉一个测试隔离坑（2026-12-11）

I.11 修的是"上游把计划当 delta 流出来时，桥不要把它当正文转发"，当时只有 `StreamGate` 的**状态机**判据，
**接线**没有证据。现在同一个假上游把两种流都喂一遍（提示含 `PLAN` ⇒ 计划流；其余 ⇒ 答案流）：

```
计划流 ⇒ 正文块 []            · 回复 "算好了 7^9"     ← 计划一块都没进正文，答案来自收尾帧
答案流 ⇒ ["第一块","第二块"]  · 回复 "第一块第二块"   ← 逐块转发，拼回原文
```

变异真跑：闸拆掉 ⇒ 计划流三块全进正文（**红**）；一块都不转发 ⇒ 答案流为空（**红**）；
首块判定改窄成只认 `{"plan"` ⇒ 计划被当答案（**红**）。

**修掉一个测试隔离坑（差点把两个用例一起弄红）**：两个用例原先都用 `std::env::set_var` 设
`ANAPHASE_ENDPOINT` —— 进程级全局变量，**并行跑时互相改地址** ⇒ 有一次两个都失败。
`live-agent` 本来就认 argv 里的 `http…` ⇒ 改成**位置参数传**（每个子进程自己的地址），连跑三遍稳定绿。
⇒ 纪律：**并行测试不许改进程级环境**；能当参数传的就当参数传。

### I.36 冷启动连不上上游时，桥说清"这是哪条链"（2026-12-11 · 两向端到端）

`[src:fixture]` / `[src:live]` 是状态栏**必活类**之一（I.22 三族之一），它的值来自快照自己的
`metrics.fixture`。此前只钉了 Cellrix 侧的 `source_marker`（纯函数），**桥侧那一半没有判据**。

**两条判据**（`live-agent/tests/cold_start_says_which_chain.rs`，读事件流）
- 冷启动不可达（`http://127.0.0.1:9`）⇒ 首帧快照必须**自报 `fixture: true`**，且**不得**发「连续不可达」提示
  （那条提示属于"真链曾经走通又断"，冷启动没走过真链，报它会误导）；
- 上游可达（本地假上游）⇒ 首帧快照**不得**带 `fixture`（否则状态栏永远亮 `[src:live]` 不成立）。

**变异真跑**：夹具不自报身份 ⇒ 冷启动那条红；真链取回的 `metrics` 里混进 `fixture` 标记 ⇒ 反向那条红。

**一次"变异打空"（记下来）**：我第一版把 `fixture` 注入到**收尾后**那个分支——而那一段在本用例里
根本不执行（首帧来自启动时的 `upstream_bundle`）⇒ 变异是绿的、也不是判据弱。
**变异要打在判据真正经过的路上**，否则"绿"说明的是位置错，不是判据空。

### I.37 会话面板必须分清「取不到 / 0 条 / 有内容」（2026-12-11）

缺口：`fetch_sessions` 过去把**网络失败**与**真的 0 条**都返回 `Vec::new()` ⇒ 侧栏一律「会话（0）」
⇒ "上游没配/挂了"与"确实没有会话"在屏上**完全一样**（同族：跳过必须被计数）。

**改法（一处实现，三处调用共用）**
- `fetch_sessions` 返回 `Option<Vec<String>>`：`None` = 取不到，`Some(vec![])` = 真的 0 条；
- `sessions_label(&Option) -> &'static str`：`取不到` / `会话（0）` / `会话`；
- `sessions_branches(&Option) -> Vec<String>`：取不到时**写一行具名原因**（面板不留无话可说的空白）；
- 三处（启动 / 收尾恢复 / 真链快照）都改用这一对函数（此前各写一套 `if is_empty`）。

**判据**（`live-agent/tests/sessions_panel_says_why_it_is_empty.rs`，读 `Snapshot` 事件，三向）
- `/v1/sessions` 500 ⇒ 标题「会话（取不到）」且条目里**含"取不到"**；
- 200 + `{"periods":[]}` ⇒ 标题「会话（0）」且无假条目；
- 200 + 两条 ⇒ 标题「会话」且两条都在。

变异真跑：`None ⇒ "会话（0）"` ⇒ 红；`None ⇒ 空条目` ⇒ 红；`Some(空) ⇒ "会话"` ⇒ 红。

**仍具名未做**：`fetch_session_jobs`（"继续第 N 条会话"那条路径）同样把失败当空列表 ⇒
报「没有第 N 条会话」。属同一族，留下一格（它要改的是**错误文案**，不是面板标题）。

### I.38 「继续第 N 条会话」失败时也分清原因（2026-12-11 · 补齐 I.37 的同族）

`fetch_session_jobs` 同样把**取不到**与**空列表**都返回空 `Vec` ⇒ 恢复动作一律报「没有第 N 条会话」，
把"上游挂了"读成"你点错了"。

**改法**：`-> Option<Vec<..>>`（`None` = 取不到），并把文案收成纯函数
`resume_error(&Option, idx)`：
- 取不到 ⇒ 「会话列表取不到（/v1/sessions 失败）——不是「没有这一条」」；
- 真越界 ⇒ 「没有第 N 条会话（**共 M 条**）」。

**判据两向**（读 `ActionResponse`，假上游驱动）
- `/v1/sessions` 500 + 点第 0 条 ⇒ 必须含「取不到」，且**不得**含「没有第」；
- 200 + 只有 1 条 + 点第 3 条 ⇒ 必须含「没有第 3 条」**且**「共 1 条」。

变异真跑：`None ⇒ 没有第 N 条` ⇒ 红（原文：`没有第 0 条会话`）；越界不说真实条数 ⇒ 红。

### I.39 工具结果读不出来时必须具名（2026-12-11 · 同族最后一格）

桥把收尾帧里的 `tools` 当 JSON 数组发成 `ToolCallStart/End`。过去**解析失败**或**不是数组**
都只是"不发事件" ⇒ 屏上等于"这次没有调用工具"，与"调用过但结果读不出来"**完全同形**。

**改法**：`tools_raw` 的处理从"两层 `if let`"改成 `match` 三层，失败两支各发一句具名读数：
`[tools:unparsable] 工具结果不是数组（N 字节）` / `[tools:unparsable] 工具结果解析失败：…`。
（前缀故意用 ASCII：这条会出现在状态行，读的时候不依赖宽字符对齐。）

**判据两向**（假上游驱动，读事件流）
- `tools` 是字符串（能解析、不是数组）⇒ 状态行出现 `[tools:unparsable]`，且 Tool 事件 **0** 条；
- `tools` 正常数组 ⇒ 有 **1** 条 Tool 事件，且**没有**该提示（不许常驻噪音）。

变异真跑：不是数组就静默 ⇒ 红；正常也不发 ⇒ 红。

### I.40 「连上了但形状不对」不得被读成「连不上」（2026-12-11 · 桥侧同族收口）

`upstream_bundle` 过去把**请求失败**与**响应缺字段**都返回 `None` ⇒ 一律按"上游不可达"处理
（回落夹具 / 累加不可达计数）⇒ **两种病一处读法**：上游明明回了 200，屏上却说"上游暂不可达"。

**改法**：`-> Result<_, BundleErr>`，`BundleErr { Unreachable, Malformed(&'static str) }`。
`Malformed` 的三处成因都具名（无 `projection` / 缺 `semantic_tree` / 缺 `metrics`）：
- 启动期：manifest **之后**发一句 `[upstream:malformed] …（已回落夹具）`，然后照旧回落夹具；
- 收尾期：发 `[upstream:malformed] …`，且**不**累加"不可达"计数（那是另一条故障线的信号）。

**一个协议顺序的坑**：我第一版把启动期提示写在 `Manifest` **之前** ⇒ 读端直接判
`First event must be manifest/update` ⇒ 全部用例连接失败。提示必须排在 manifest **之后**。

**判据三向**（假上游，读事件流）
- 缺 `metrics` ⇒ 有 `[upstream:malformed]`，**不得**有"暂不可达"；
- 缺 `semantic_tree` ⇒ 同上；
- `/v1/agent/snapshot` 500 ⇒ **不得**报形状问题（那属于不可达那条线）。

变异真跑：缺 `metrics` 不报 ⇒ 红；缺 `tree` 不报 ⇒ 红；同义改写 ⇒ 仍绿。

### I.41 P1-b 的"负载证据"补测：真链形态也没到触发线（2026-12-12）

I.9 把 P1-b（只重画最后一条消息）**按读数延后**，触发线是"单帧装配 > 8ms"。当时的读数只有**纯正文**形态；
真链上每条消息通常还带 **Reasoning + Tool 块**。本轮把那一组补进同一个可复跑的量具
（`ui/tests/assembly_cost_reading.rs`，`--ignored`）：

```
纯正文：            msgs=1 2.90ms · 8 3.67ms · 24 4.00ms · 64 4.03ms
过程块 + 工具块：   msgs=4 3.51ms · 8 3.73ms · 16 3.83ms · 24 3.95ms
```

⇒ **真实形态下 24 条也只 3.95ms**，离触发线（8ms）差一倍以上；而固定开销 ~2.9ms 占七成，
边际仅 ~0.05ms/条 ⇒ 即便做 P1-b，最好情况也只省 ~1ms（≈25%）。
（`msgs=24` 与 `64` 几乎相同：记录区只画 24 行，多出来的消息不参与装配——这是"O(可见)"而不是"O(总量)"。）

**结论不变**：延后成立，且现在**有真链形态的证据**，不再只是"缺证据所以先不做"。
触发条件与日落仍按 I.9（单帧 >8ms / P4 真长会话 / 真机可感卡顿；`2027-01-31` 复查）。

### I.42 P4「长会话虚拟化」：**需求已被 tail 窗口满足**——先证明不需要（2026-12-12）

P4 一直挂"**等负载证据**"。本轮把那个证据做出来（同一个可复跑量具，`--ignored`）：

```
过程块 + 工具块：  msgs= 24 3.95ms · 200 4.01ms · 500 4.00ms · 2000 4.02ms
滚到最旧一端：     msgs=200 4.04ms · 500 4.00ms · 2000 4.03ms
```

**2000 条与 24 条同价**（差 <2%），滚到最旧一端也不涨价 ⇒ 记录面板本来就是 **O(可见)**：
`tail` 窗口（`history.iter().take(end).rev().take(second)`）已经把"看不见的消息"挡在装配之外，
这就是 P4 要的虚拟化。

⇒ **结论：不做新的虚拟化层**。理由是实测的（曲线平到 2000 条），不是"还没到需要的时候"。
**具名未测**：这条量的是**装配/绘制成本**，不是**内存**（2000 条 `ChatEntry` 仍在内存里）——
真要收内存得先有"内存压力"的读数，现在没有；要收也属另一格（且是 ②：改数据结构）。

**触发（若将来真需要）**：单帧装配随**总量**增长（本表不再平）· 或出现可观测的内存/GC 压力读数。

### I.43 全仓"孤儿源文件"普查：0 个（量具先自证，第一版规则是错的）（2026-12-12）

I.30 在 `ui/src/tui/` 抓过一次"**从来没被 `mod` 声明 ⇒ 从未编译**"的文件。本轮把这个普查做到全仓。

**量具第一版错了**：写检查器时我按"`mod x;` ⇒ 在**父目录**找 `x.rs` / `x/mod.rs`"来解析，
于是 `transport` 报了 **3 个孤儿**（`uds/{config,server,session}.rs`）——**误报**。
Rust 的真实规则是：
- `src/lib.rs` / `src/main.rs` 里的 `mod x;` ⇒ 同目录找 `x.rs` / `x/mod.rs`；
- **`src/a.rs` 里的 `mod x;` ⇒ 在 `src/a/` 下找**（不是 `src/`）。

改对规则后：

```
cli 1/1 · layout 9/9 · live-agent 1/1 · mock-agent 1/1 · protocol 23/23 · transport 24/24 · ui 41/41
孤儿源文件 = 0
```

⇒ **全仓没有"没被编译的源文件"了**（I.30 那两具是唯一的）。**不新增工具**：普查为空时不值得
再养一个常驻仪器（"仪器不在树上与死掉同形"，但没有东西可查时加仪器只是负债）；
将来若再出现，按本节的规则重写即可（规则错一次就够了，记在这里）。

### 4.11.6 四要素·**登记草稿（带现量坐标）**（2026-12-12 · append-only，未开工）

> 本节把 §4.11.2 的"候选"升级为**可裁决的登记草稿**：每格给**来源路径 + 命令 + 读数**；
> **占位一律标「无推导来源，待 owner 填」**——不替 owner 填值。四要素登记完成 **≠** 获准开面。

| 要素 | 现量坐标（路径 / 命令 / 读数） | 待 owner 填（**无推导来源**） |
|---|---|---|
| **① 面本身** | `node tools/surface-count.js` ⇒ `期望 [5,19,4,0] · 实得 [5,19,4,0]`，第 4 位 = **Cellrix HTTP 监听面 0**；视觉出口现为静态单文件页 `snapshot --html`（`cli/src/main.rs` 的 snapshot 分支） | 端口号（`50062` 只是示意）；是否允许"浏览器里点"这一形态本身 |
| **② 路由清单** | anaphase 现 **19** 条（`grep -c "\.route(" ../anaphase-helix/src/main.rs` = 19）；Cellrix 现 **0**；最小形状：`GET /`（页面）+ `GET /events` | `/events` 用 **SSE 还是轮询**（两种都无现量依据）；超时/重连参数 |
| **③ 认证与绑定** | anaphase 全局鉴权：中间件 `../anaphase-helix/src/main.rs:750`；**open 列表在 `:764`**（`/v1/bind/*` + `/v1/health`）；Cellrix 侧**无任何凭据存储**（`grep -rn "Bearer\|token" --include=*.rs cli/ ui/` 无命中） | 若走"复用 Bearer"：**跨进程共享 `bind_state` 的方式**；绑定有效期 |
| **④ 退出条件** | **占位**。填之前先满足一条形状要求：**必须能被一条命令判定**（否则就是本文档反复纠的"无推导数字"） | `N` 次不同构 / `30` 天无使用方——**两个数都没有推导来源** |

### 4.11.7 触发未到的两块前置（现量）

**(a) P1 八场景**（逐字来自 `docs/VISION.md:446`，同列于 `docs/PLAN.md:163`）：
崩溃恢复 · 多客户端 · 断线重连 · 权限位 · 协议版本 · 背压 · 会话删除 · hash 域一致。
**现量（本轮实测，按"源码/测试里出现该词的**文件数**"计）**：

```
崩溃恢复 0 · 多客户端 1 · 断线重连 1 · 权限位 2 · 协议版本 2 · 背压 2 · 会话删除 2 · hash 域一致 0
```

⇒ 八项**没有一项**有对应判据（出现词 ≠ 有判据）；"开工前置（全部未满足）"这句（`docs/PLAN.md:163`）**仍然成立**。

**(b) 面计数登记规则**（`tools/surface-count.js` 的默认期望 `[5,19,4,0]`；CI **不许**带 `--expect`，
由 `gate_inventory_check.js` 守）。三条路径对期望值的**具体变化**：

| 路径 | 期望值变化 | 必须同批做的事 |
|---|---|---|
| **A · Cellrix 起 HTTP** | `[5,19,4,0]` → `[5,19,4,1]` | 改默认期望 **+** 新路由登记 **+** 认证口径写进 ADR/裁定（属 ②） |
| **B · anaphase 加静态路由** | `[5,19,4,0]` → `[5,20,4,0]` | 同上；**另加**"改鉴权 open 列表"这一条（`:764` 现只有两条 open） |
| **C · 不开面** | 不变 | 只加页面热刷新/`--watch`，**面计数与登记规则都不动** |

规则一句话：**期望值与开面必须同一提交改**——否则 `surface-count` 当场红（这条本身就是"开面不许悄悄开"的判据）。

### 4.11.8 生态归属 + 四要素 ↔ 链-6 七要素（**推演，提议；不进验收**）

生态 SSOT：`helix-mind/docs/helixECO/ECOSYSTEM.md`。归属核对（本轮只读）：

| 仓 | 归属 | 现量坐标 |
|---|---|---|
| **Cellrix** | **展示层**（消费者；不拉起服务） | 面 0；`snapshot --html` 静态出口；本文件 |
| **anaphase** | HTTP 事实源（19 路由 + 全局 Bearer） | `src/main.rs:506-530`（路由）/ `:750`（鉴权）/ `:764`（open 列表） |
| **phyt-DNA** | **仪器仓**（扫/门/护栏），**不产出判定** | `tools/validate.sh`、`spec-lint.sh`、`xray.sh` |
| **helix-mind** | **编排**：`tools/gates.sh` 只决定"跑哪些仓、什么顺序"，**不是新判据** | 本轮实测 14 PASS / rc=0 |

四要素 ↔ 链-6 七要素（**对应关系是推演**，只作裁决材料；链-6 的签署仍归人）：

| 链-6 七要素 | 本格取什么 |
|---|---|
| 触发条件 | §4.11.5 的"场景已登记、触发未到"：需**一个"必须在浏览器里点"的实例**（`docs/PLAN.md:138` S1 异步审批是登记的场，不是触发） |
| 人类确认 | owner 对本节的**一句话**（A / B / C）；AI 无自批权 |
| 补偿控制 | 若选 A/B：**面计数与路由同批登记**（`surface-count` 红）+ 认证口径写进裁定 |
| 日落 | ④ 退出条件；**数待 owner 填**，到期自动失效（不设永久面） |
| 风险接受 | 开面带来的跨机可达性/凭据泄露面；**由 owner 具名接受** |
| 回退条件 | 出现"页面正确但门红"或"页面缺失数据却显示正常" ⇒ 立刻回退到 C（不开面） |
| 不对称性 | **收窄**（关面/删路由）可自动做；**扩大**（开面/加路由/改 open 列表）必须人工批准 |

### 4.11.9 同构前置（**已定，不许另起一套**）

- `ADR-0021` 的结论句（`:51-58`）：TUI 走「协议 `GridDefinition` → 布局引擎 → `ui`」，
  而旧 `cellrix-web` **整体绕开协议模型**，是"界面凭凑式"的**可证根因**；T1a（`:217-219`）把装配数据化后
  输出与旧机制**逐字节相同**；命名纠错（`:166-167`）：`GridSlot`=槽位、`GridDefinition`=网格，
  **不叫"格/格谱"**。
- ⇒ **Web 侧必须消费同一协议投影**（`projection` / `semantic_tree` / `GridDefinition`），
  **不得**另起一套页面装配、不得自造槽位名词。现量：§4.10 的同构判据
  （`cli/tests/html_projection_matches_the_grid.rs`，判「页面字 == 网格字」）**仍绿**。

**一次性探针（本轮跑过，不新增常驻仪器）**：对本节原文查"另起装配 / 绕过 GridSlot / 自造槽位名词"
⇒ **0 命中**；删任一要素或把"待 owner 填"改成具体数字 ⇒ 观察者应视为**草案失真**
（本条只作为读数形状记录，**不接成常驻门**：那会把"owner 填值"也判红）。

**边界重申**：不新增监听面 · 不改 anaphase 鉴权/路由 · 不销既存红 · 不改 ADR 状态 · 不动协议正文 · 不替 owner 选 A/B/C。
**四要素登记完成 ≠ 获准开面。**

#### 4.11.9·订正（2026-12-12 · append-only：上面那句"0 命中"是**探针本身的错**）

上条写"对本节原文查『另起装配 / 绕过 GridSlot / 自造槽位名词』⇒ **0 命中**"。实测是 **3 命中**——
命中的是**禁令句自己**（本节写着"不得另起一套装配、不得绕过 `GridSlot`"）。
⇒ 与 I.33 那次同一族：**判据/探针会匹配到自己写下的词**。

同样的错还出现在"新增监听面"那条：我临时用 `grep -rn "TcpListener::bind\|axum::serve\|ServeDir" cli ui live-agent mock-agent`
得到 **5 命中**，看上去像"新增了面"；逐条看文件，5 处全在 `live-agent/tests/*`（本轮写的**假上游**测试服务器），
**生产代码 0 处**。权威量具仍是 `tools/surface-count.js`（它排除了 `cfg(test)`）：
`期望 [5,19,4,0] · 实得 [5,19,4,0] ⇒ 一致`。

⇒ **结论不变**（没有新增面、草案不含"另起装配"的写法），但**读数得改口径**：
- 面：只看 `surface-count` 的**第 4 位**，不看裸 grep（裸 grep 会把测试夹具算成生产）；
- 草案措辞：禁令句要用**引号包住并标注"（禁）"**，否则下次探针还会命中它自己。

### 4.11.10 owner 改向：**WebUI 必须有、接受半成品** ⇒ 走 A 的最小只读形态（2026-12-12）

> **本节的裁决来自 owner 本人在对话里的原话**（不是转述）：
> 「WebUI 我是觉得必须要有的，而且我接受半成品，起码让我看到界面，有问题也可以提前观察和沟通。
> 然后再慢慢完善细节即可，有 Tui 在，WebUI 即便半成品，也不阻塞什么。」
>
> ⇒ 据此**不采纳**"已裁 C（不开面）"的任何转述：C 与本句相反。按原话走 **A 的最小形态**：
> 只绑回环、只读、无鉴权、无写操作，**半成品是显式写明的**，`serve` 子命令不开时**没有面**（默认行为不变）。

**已落地（产品代码）**

```
cellrix-cli serve --mode stdio --exec <agent> [--bind 127.0.0.1:0] [--refresh-ms 1000]
  GET /       页面（每 refresh-ms 拉一次 /state；前端**不重算投影**）
  GET /state  同一份投影的文本：status/epoch/nodes/rows 头 + `cellrix_ui::rows(&snap)` 的逐行
```

**四要素现在填到哪（③④ 仍需 owner 追认/填值）**

| 要素 | 现量 | 待定 |
|---|---|---|
| ① 面 | **1**（`surface-count` 期望同批改为 `[6,19,4,1]`；第 4 位由 0→1） | 端口默认 `127.0.0.1:50062`（`--bind` 可改，**只接受回环**） |
| ② 路由 | **2**（`GET /`、`GET /state`），其它一律 404；**无写入口** | 交互（点/确认）要等 owner 选"要不要写操作" |
| ③ 认证 | **不做鉴权，只绑回环**；`--bind 0.0.0.0:*` **被拒并具名** | 若要跨机可达 ⇒ 必须先有鉴权口径（属 ②） |
| ④ 退出条件 | **仍未填**（无推导来源） | `N` 次不同构 / `30` 天无使用方——owner 填 |

**判据**（`cli/tests/serve_is_loopback_read_only.rs`，三向）
1. 非回环 `--bind` ⇒ **被拒且具名**（"只允许回环"）；
2. `/state` 的行 == 同一份 `rows()`（含 `System State`/`Trajectory`/`Send`/`对话`），其它路径 404，POST **不可能成功**；
3. agent 连不上 ⇒ `UNREACHABLE` 具名（**不显示伪造内容**）。
变异真跑：不判回环 ⇒ 红（且**进程挂住**——见下）；另起一套装配 ⇒ 红；连不上装成正常 ⇒ 红。

**两条自己踩的坑（记下来）**
- 拒绝用例第一版用 `.output()`：变异后服务**一直跑**，`.output()` 永久阻塞 ⇒ 我的变异挂死 25 分钟。
  改成"等 5 秒没退出就判红并 kill"。
- 端口写死（`50064/50065`）：前一轮残留监听会让"恢复后"仍红。改成 `:0` 由内核分配、**从就绪行解析真实端口**，连跑三遍稳定绿。

**边界没越**：不改 anaphase 鉴权 open 列表/路由（B 路径没碰）· 不销既存红 · 不改 ADR 状态（`ADR-0021` 仍是 Proposed）· 协议正文未动 ·
`ADR-0048` 的层归属未改（本面属**展示层出口**，不是新的事实源）。

#### 4.11.10·附：两条接线当天的坑（2026-12-12）

1. **`no_byte_slices_on_text` 对字节缓冲误报**：`serve.rs` 里从 `[u8; 2048]` 取前 `n` 字节——
   合法，但判据是**文本模式**匹配，分不清 `[u8]` 与 `str`。处理：改成 `.get(..n)`（**不放 ALLOWED**，
   那样以后真出文本切片也不会被抓）。**第一次改完仍然红**——因为我把那种区间写法**照抄进了注释**，
   判据匹配到注释自身。（本会话第三次"判据匹配到自己"。）
2. **拒绝用例写成阻塞式 `.output()`**：变异去掉回环检查后服务一直跑，`.output()` 永久等 ⇒ 变异挂死 25 分钟。
   改成"等 5 秒没退出就判红并 kill"；端口也从写死改成 `:0` + 从就绪行解析（残留监听不再干扰）。

### 4.11.11 只读面补一行**读数原语**；顺带抓到"夹具不自报身份"（2026-12-12）

**① `/state` 多一行 `meta:`**（与 TUI 状态栏**同一批判定函数**，只是排版成文本）：

```
status=ready epoch=0 nodes=5 rows=6
meta: fixture=true hidden=1 dead=0 unbound=0 (w=100 h=30)
```

- `fixture` ← `metrics.fixture`；`hidden` ← `condition_partition`（已扣掉死条件）；`dead` ← `dead_conditions`；
  `unbound` ← 布局输出的 `unbound_nodes`；布局算不出 ⇒ `layout=UNMEASURABLE`（**不报 0**）。
- **不在这里重排** `[src:…]` 那些标记：标记排版属视图，这个面是另一个视图；两边共享的是**判定**。

**② 因此抓到一个真缺口**：`mock-agent` 从不设 `metrics.fixture` ⇒ 状态栏 `[src:…]` 会把**夹具**报成 **live**。
那一格是**必活类**，"读错 = 在跑哪条链只能靠推断"（本季两次假绿的来源）。已让 `mock-agent` 自报身份，
并加判据：`/state` 必须含 `meta: fixture=true`；变异（不自报）⇒ 红。

**③ 第四次踩同一条绳**：该判据的第一版对变异**报绿**——`cargo test -p cellrix-cli` **不重建 `mock-agent`**，
跑的是旧二进制。改用 `common::fresh_binary("mock-agent")` 后变异立刻红。
（同一个坑本会话已四次，工具在 `cli/tests/common/mod.rs`；**新写的 pty/子进程用例一律走它**。）

**④ 采纳 YB 的三条**（本轮一并执行）
- **写操作不做**：有写入口就必须先有鉴权口径（②），现在只绑回环、无鉴权 ⇒ 加写操作等于同时动两格。**不做**。
- **④ 退出条件不填数**：「未填（无推导来源）」本身就是**有效登记**，不是漏洞；将来给一条可跑的探针命令再填。
- **不拿本机回环地址当读数背书**：读数以 `cli/tests/serve_is_loopback_read_only.rs` 为准；
  `curl http://127.0.0.1:<port>/state` 只是那一刻的本机证据，地址不是仓内容。

### 4.11.12 只读面的**延迟读数**与一条**具名局限**（2026-12-12）

**(a) 延迟（每请求重连一次 agent 的代价，本机实测三遍）**

```
/v1 对比：mock-agent（夹具）  10–30ms
          live-agent（真链）  80–100ms
```

⇒ 按默认 `--refresh-ms 1000` 打开页面时，每次重取的代价约 0.1 秒、占用不到一成 CPU；
**半成品在当前形态下可用**（不是"先跑起来再说"，是量过）。

**(b) 具名局限：只读面显示的是「投影」，不是「对话记录」**

`/state` 的行来自 `cellrix_ui::rows(&snap)`——**语义树/面板**。而对话记录（谁说了什么、块列表）
活在 **TUI 进程的 `AppState.chat_history`** 里，**不在快照里**（真链的 `history` 节点只有
`{"history": true}` 这个标记，没有正文）。所以浏览器里能看到面板与读数，**看不到聊天内容**。

三条可选形状（都改拓扑，属 ②，**我不选**）：

| 形状 | 含义 | 代价 |
|---|---|---|
| **S1 面进 `run`** | TUI 进程里同时开只读面，直接读 `chat_history` | 面与 TUI 同生共死；TUI 变成"带服务"的进程（层归属变化） |
| **S2 面保持独立** | 现形态：只看投影与读数 | 看不到对话；要看得让 agent/anaphase 把记录放进投影（协议面变化，属协议正文） |
| **S3 IPC 搭桥** | TUI 把一个只读快照写到 UDS/文件，`serve` 读它 | 多一条进程间契约；两个进程的生命周期要一起管 |

**b 的边界**：本条只登记局限与三条形状，**不推荐、不动手**；`serve` 现在**没有**任何"看起来像对话"的伪造内容
（没有数据就只显示面板与 `meta:`）。

### 4.11.13 第四条形状 **S4「让对话记录进投影」**：代价登记（2026-12-12 · 未立项、未裁）

> 4.11.12 的三条形状（S1 面进 `run` / S2 保持独立 / S3 IPC 搭桥）都不动协议。
> 本条登记第四条：**把对话记录放进投影**，让"只看投影的面"也能看到聊天内容。
> **只写代价与坐标；不推荐、不裁、不动手**（登记 ≠ 获准改协议）。

**S4 要动的三处（逐项坐标）**

| 要动的形状 | 坐标 | 现量 |
|---|---|---|
| 快照字段 | `protocol/src/snapshot.rs`（`SemanticSnapshot` 的字段；或 `history` 节点的 `content` 从标记变正文） | `history` 节点内容只有 `{"history": true}`（真链投影与夹具同形） |
| 协议版本门 | `transport/src/version.rs:9` `PROTOCOL_VERSION = 2`；握手 `check_protocol_version` | 不等即拒、**不静默降级**（`transport/tests/p1_process_axis.rs` 三条断言在守） |
| 投影源 | `../anaphase-helix/src/ci144/mod.rs:239` `project_snapshot()` | 逐字段从 `AgentSnapshot` 映射；**记录不在 anaphase 的那份事实里** ⇒ 还要先在 anaphase 侧造出它 |

**改动面估算：哪些判据会自然覆盖、哪些必须新增**

| 判据 | 会不会自然覆盖 S4 |
|---|---|
| `tools/p0a_domain_check.js` | **会**：`SemanticSnapshot` 在枚举表里（`:29`）⇒ 新字段**未归类即红**（这正是它该拦的） |
| 版本门 `check_protocol_version` + `p1_process_axis.rs` | **会**：改 `PROTOCOL_VERSION` 就必须同步那条三断言（不匹配拒绝 / 匹配通过 / 文案含 no silent downgrade） |
| `tools/docs_vocab_readout.py --check` | **部分**：新线名词进代码会让 `② code_only` 增长；子集声明下不入判据 ⇒ 必须**追加声明/订正**才诚实，否则文档悄悄落后 |
| `cli/tests/html_projection_matches_the_grid.rs` | **部分**：只覆盖"页面字 == 网格字"；新字段若不上页面则覆盖不到 |
| `cli/tests/serve_is_loopback_read_only.rs` | **部分**：只覆盖"不伪造/不写/只回环" |
| **必须新增**（现在没有） | ① **两条流不得重复正文**（事件流 `append_stream_delta` 与快照投影同时带正文 ⇒ 同一句话两份，正是 F5 时代的旧病）；② **老客户端 fail-closed 的具名告知**（版本门拒了要给得出原因）；③ **记录同源**：投影里的正文与 TUI 记录必须是同一事实（否则就是第二真源） |

**复用薄层 vs 新契约（两种代价，各一句）**
- **复用薄层**（S1）：读 `AppState.chat_history` 直接排版——**零协议改动、零新依赖**；代价是 TUI 进程多一个只读面（拓扑变化，须 owner 认）。
- **新契约**（S4）：投影带正文——**要动协议字段 + 版本门 + 跨仓投影源**，并新增上面三条判据；换来的是"面可以完全独立于 TUI 进程"。

**与既定边界的关系（事实陈述，不是推荐）**：S4 会同时触碰「协议正文（含 `PROTOCOL_VERSION`）」与「跨仓投影源」，
而这两项都在本格的**边界清单**里（"不动"）。⇒ 它若要推进，先得有人**具名打开这两道门**；本条不代为打开。

**占位（无推导来源，待 owner 填）**：投影里记录的**保留窗口**（多少条/多少字节）、
以及"老客户端得体的失败提示"的**具体措辞**——两个都无现量依据。

### 4.11.14 外部谱系**不进仓**；改用 owner 的口径做一条**可核**判据（2026-12-12）

**驳回外部路标旁注（不写入仓）**，理由三条（都可复核）：
1. 转交物自述「**22 个链接资源解析全部失败、未参与背书**」，且报告与附件在沙盒路径
   `/data/workspace/…` 下、**本仓读不到** ⇒ 一条也无法核。把不可核的二手概述写进 ADR/PLAN，
   等于在本仓最看重"可复核"的地方插入不可复核的内容（链-1：前沿只补边界、不进验收）。
2. 它建议的判据是**对散文的词表审查**（"出现『遵循/对齐/兼容/依据 X 规范』⇒ 红"）——那守的是措辞，不是行为；
   本仓已有 `check-terms.py` 之类管术语的地方，再叠一层只会制造噪音。
3. 编号顺序、年份、厂商名单都属于"看起来权威但无法在仓内复核"的材料；本卷已多次因这类东西返工。

**吸收的一点（不涉外部材料）**：把 owner 的**定义**当成判据来用——
「同构 = 两侧对**同一份事实**直接下动作，agent 不需要 OCR、不需要点鼠标也能按下 enter」。

**据此新增的可核判据**（`ui/tests/buttons_without_action.rs` + `/state` 的 `no_action=` 读数）

```
buttons_without_action(&snap) -> Vec<id>   // 屏上有 ActionButton，但 action_id 空/缺 ⇒ 破口
```

判据两向：有 `action_id` ⇒ 不算；空/缺（含**纯空白串**）⇒ 算；**非按钮节点缺 `action_id` 不算**（它本来就不能按）。
变异真跑：连面板也算 ⇒ 红；空白串不算 ⇒ 红。

**现量读数**
- 真链投影：`ActionButton` **1** 个（`send_message`），**有** `action_id` ⇒ 破口 **0**；
- 夹具（mock-agent）：`meta: … no_action=0`。

**边界照旧**：不引外部依据、不改术语、不动协议/`PROTOCOL_VERSION`、不动 anaphase 投影源、不改 ADR 状态；
四条形状（S1/S2/S3/S4）与占位**原样**，仍不替 owner 选。

### 4.11.15 同构的另一半：**有 id，但 agent 没声明过**（2026-12-12 · 抓到夹具一处实证）

4.11.14 查的是"按钮**根本没有** `action_id`"。另一半更隐蔽：**有 id，但 `manifest.actions[]` 里没有它**
——按下去会派发到一条**没被声明**的动作，而"agent 能按下 enter"的前提正是"它声明过这条路"。

**新增判据** `undeclared_actions(&snap, &manifest) -> Vec<(node_id, action_id)>`，并进 `/state` 的 `meta:` 行。

**它当场抓到一处实证**（`mock-agent`）：`chat` 面板上的按钮派发 **`send_message`**，
而 `actions[]` 里一直只写 `scrape` / `critical_action` ⇒ 夹具"屏上能按、能力清单里没有"。
修法：给夹具补上 `send_message` 声明（它本来就接受这条动作，只是没声明）。

**读数（同一命令，只在夹具那侧改动前后各跑一次）**

```
夹具回退到"未声明"状态： meta: … no_action=0 undeclared=1
补上声明之后：           meta: … no_action=0 undeclared=0
真链投影：manifest.actions = [status, send_message] · 按钮派发 send_message ⇒ 未声明 0
```

**判据两向**（`ui/tests/buttons_without_action.rs` 追加 1 条）
- 声明过 ⇒ 不报；没声明 ⇒ **点名**（`(node_id, action_id)`）；清单为空 ⇒ **一切派发都算未声明**（不静默放行）。
- 变异真跑：不查声明清单 ⇒ 红。

⇒ 至此"agent 能按下 enter"这条 owner 口径在仓内有两条可红判据：
**有路可派发**（`no_action=0`）+ **这条路被声明过**（`undeclared=0`）。

#### 4.11.15·附：CI 抓到两个**平台差异**（2026-12-12，都已修）

CI 459 在 `① Rust 侧（硬门）` 红，注解只有两行可用信息：
`read: Os { code: 104, kind: ConnectionReset }` 与 `test failed: serve_is_loopback_read_only`。

1. **只读面的连接被 RST**：原来"读一次请求就回、随即 close"——接收缓冲里还有未读字节时，
   Linux 会发 **RST**，客户端连响应都收不到（**macOS 不发** ⇒ 本机三遍全绿、CI 必红）。
   修：读到头部结束符（或 64KB 上限）再回；回完先 `shutdown()` 写端，再把余下字节读干（200ms 上限）才 drop。
2. **`no_byte_slices_on_text` 再把合法的 `[u8]` 切法判红**：`chunk[..n]` 作用在字节数组上，
   判据是文本模式匹配、分不清 `[u8]` 与 `str`。修法同前：改用 `.get(..n)`，**不放 ALLOWED**
   （放了以后真出文本切片也不会被抓）。

⇒ 两条都是"**本机绿、CI 红**"，与 I.32 那次（依赖警告按平台不同）同一族：
**跨平台的差异要么被排除在判据之外，要么在代码里写对**，不能靠"我这儿跑过"。

### 4.11.16 同构破口**上屏**：`[action:N no-id]` / `[action:N undeclared]`（2026-12-12）

4.11.14/15 的两条判据只在 `/state` 的 `meta:` 与单测里。但 TUI 才是主面：**破口的表现是"按了没反应"，
而"没反应"与"没这个按钮"在屏上同形**（本卷反复那一族）。⇒ 两类破口进状态栏，且列进**必活类**。

```
[action:1 no-id]        屏上有 ActionButton，但没有 action_id（Enter 无所指）
[action:1 undeclared]   有 action_id，但 manifest.actions[] 里没有这条（派发到没声明的路）
```

**判据**
- 纯函数两向（`action_hole_markers`）：0/0 ⇒ 空；各自 >0 ⇒ 各出一条；
- 端到端三条：没 id ⇒ `[action:1 no-id]`；未声明 ⇒ `[action:1 undeclared]`；**健康 ⇒ 两条都不许出现**；
- 必活类结构判据：`[action:` 进 `is_must_keep` ⇒ 名单快照必须同步（它**当场红了**，正是该红）。

变异真跑：状态栏不画 ⇒ 端到端红；把 `[action:` 从必活类拿掉 ⇒ 结构判据红。

**读数的分工（同源不重排）**：TUI 画两条标记；`/state` 的 `meta:` 画同一份判定的**计数**
（`no_action=` / `undeclared=`）。两处都调 `buttons_without_action` / `undeclared_actions`，
**没有第二份判定**。

### 4.11.17 没有 `action_id` 的按钮：**不派发，只说话**（2026-12-12）

上一格让破口"上屏"，但**派发本身**还在做错事：`handler.rs` 把缺失的 `action_id` 补成
**`"unknown"`** 再发出去——等于**替 agent 编了一个动作名**，请求必失败，而屏上只显示"没反应"。

**改法**：`Enter` 分支先判 `action_id` 是否非空（去空白）；空 ⇒ **不派发**，写一句具名读数：
`[action:no-id] 未派发：按钮 <id> 没有 action_id`。（借用冲突的处理：先把话算出来，出 `snap` 块再写。）

**判据两向**（端到端，按键走 harness）
- 焦点在无 id 的按钮上按 Enter ⇒ 状态行出现 `[action:no-id]`；
- 有 id 的按钮 ⇒ **不**出现这句（它该走正常派发）。

变异真跑：拒绝但不说话 ⇒ 红；**退回编造 `"unknown"`** ⇒ 红。

⇒ 与 4.11.14–16 合起来，"人可见 ⇒ agent 必须能按下"这条口径在三个层面都有判据：
**判定**（两个纯函数）、**上屏**（状态栏两条标记，必活类）、**派发**（不许编造动作名）。

### 4.11.18 三条复核读数：两条吸收为判据、一条只具名（2026-12-12）

**① `/state` 不该做 HTML 转义 —— 吸收**（这条是真缺陷，不是风格）
`/state` 是 `text/plain`，页面用 `textContent` 赋值 ⇒ 浏览器**不解析**标签，转义的威胁模型不成立；
而转义把 `<` 变成 `&lt;`（4 个字符）⇒ `/state` 上的字 **≠** `cellrix_ui::rows()` 的网格字，
"人和模型能指着同一个格子说话"当场不成立（那条正是 `ui/src/grid.rs` 头注释的承诺）。
⇒ 文本分支不再转义；页面模板里只有本文件写死的常量、不需要转义函数，`esc()` 随之删除。
判据：`state_body()` 的单元判据（含 `<b>a & b</b>` 的节点 ⇒ 投影行**原样**出现、**不得**出现 `&lt;`/`&amp;`）+ `esc_free` 两向。
变异真跑：文本分支又转义 ⇒ 红。

**② Host 头只认本机 —— 吸收**（判为**不是鉴权**，所以不属 ② 那格）
只绑回环挡不住"别的域名解析到 127.0.0.1"：那种情况下浏览器把页面当真发给那个域名，`/state` 被跨站读走。
这一条**没有凭据、没有身份**，只是把这个端口钉死在 Host 上。判据：`Host: 127.0.0.1` ⇒ 200；`Host: evil.example` ⇒ **403 具名**。
变异真跑：撤掉校验 ⇒ 红（原文 `HTTP/1.1 200 OK`）。
（顺带：`host:` 之后取字符用 `chars().skip(5)`——`no_byte_slices_on_text` 又抓到一次方括号区间，**第三次**，仍按"改写法不改判据"处理。）

**③ `meta:` 的固定视口 —— 只具名，不接门**
`readings_line()` 用 `width=100 / height=30` 算布局；而 TUI 状态栏用的是**真实终端尺寸**。
与 TUI 共享的是**判定函数**、不是**输入尺寸** ⇒ `hidden/dead/unbound` 两个面上可能不同值。
⇒ 具名局限：**固定视口读数 ≠ 真实终端尺寸读数**；要一致，得把视口当参数传进来（属另一步，不承诺）。

#### 4.11.18·附：修一条**假红**（`p3_real_tui` 的 3 秒窗口）

CI 464 又红在 `transport/tests/p3_real_tui`：`真实 TUI 必须把文件内容画出来`，而 `finished in 3.02s`
——那是**我们自己的 3 秒读窗口到点**，不是 nano 没画。run 460/464 各栽一次、461/463 又绿：
**flaky 的假红**（phyt 的"恒红/假失败"同族：仪器故障，不是被检物有问题）。

**改法**（只改测试，不改判据强度）：
- `read_until(pane, needle, limit)`：**条件驱动 + 上限**（看见即返回；真挂住仍在上限处失败），
  失败信息里带"等了多久"，一眼分清"慢"与"没画"；
- 上限从 3 秒提到 **20 秒**（CI 负载下的真实需要），两条用例都用它；
- **补一个 400ms 静默窗口再按键**：内容出现 ≠ 可以按键——nano 可能还在初始化、会把先到的 `Ctrl-X` 冲掉
  （这条是我改完第一次跑时**新暴露**的：内容有了、退出超时）。

本地连跑三遍 1.04–1.06s 稳定绿（原来固定 3 秒：慢机器上必假红，快机器上白等）。

### I.44 一处**结构级腐烂**：`CellrixConfig` 零消费者，而 ADR 仍以它为配置契约（2026-12-12 · 只登记，属 ②）

**读数（命令可复现）**

```
grep -rn "CellrixConfig\|UiConfig\|UiTheme" --include=*.rs . | grep -v "^./transport/src/config.rs"   ⇒ 0 行
grep -c "assert" transport/src/config.rs                                                          ⇒ 71（全在自家测试块）
grep -rn CELLRIX_UI_THEME --include=*.rs                                                          ⇒ 只在 config.rs 解析，**无消费者**
```

⇒ `transport/src/config.rs` 里的 **`CellrixConfig`，连同 `UiConfig`（theme / refresh_interval_ms / show_help /
show_title / max_log_lines）与三个 env 旋钮（`CELLRIX_UI_THEME` / `_UI_REFRESH_MS` / `_METRICS_ENABLED`）**，
在本工作区**没有任何代码读取**；本仓也没有 `config.toml` 可加载。

**为什么我没有直接删**（这条不是"顺手"，是两条硬约束撞在一起）：

1. **`ADR-0008:17` 仍写着**"配置结构体：`CellrixConfig`（日志 + 客户端 + UI + 监控配置）"——ADR 是**决策记录、不可改文本**
   （纪律：不改 ADR 状态/正文）。删掉类型 ⇒ 那条 ADR 变成指向空气的指针（正是本卷一直在抓的"文档腐烂"）。
2. 留着 ⇒ 一套**解析 + 校验 + 71 条断言**在守一个没人读的层（本卷口径："绿着守非生产对象，比不加更坏"）。

**两条出路（都要动"共享产物/决策记录"，故属 ②，我不裁）**
- **接线**：把 `CellrixConfig` 真正接给某个消费者（TUI 主题/刷新？那是设计决定，得 owner 定"哪个是消费者"）；
- **删除 + ADR 追加订正**：删类型，并在 `ADR-0008` 上**追加**一节（append-only）说明"配置结构体已移除，原因与替代"。

**复现**
```
cargo test -p cellrix-transport --lib config    # 17 条测试全绿——它们守的是"解析对不对"，不是"有人在用"
```

**边界**：本轮未改任何代码、未动 ADR、未销既存红；只把这条腐烂**具名**并给出两条路的代价。

### I.45 只读面两个"边界输入"的实测与修（2026-12-12）

按 §四 继续找可红的腐烂，这轮落在**自己刚开的面上**（新代码最容易带边界缺陷）：

| 实测输入 | 观测 | 后果 | 处置 |
|---|---|---|---|
| `--refresh-ms 0` | 页面 `setInterval(tick,0)`，就绪行仍说"每 0ms 重取" | **忙轮**：每个 tick 都起一个 agent 进程，一个笔误能把机器打满 | 夹到 **100ms 下限**，并**具名**说出被夹了 |
| `--bind 127.0.0.1`（无端口） | `Error: invalid socket address` | 只报症状，不说该怎么办 | 改成"绑不上…（地址要写 `host:port`，例如 `127.0.0.1:50062`）" |

**判据两向**（`cli/tests/serve_is_loopback_read_only.rs` 追加 2 条）
- `--refresh-ms 0` ⇒ 就绪行含「低于下限 100」且含「每 100ms 重取」；
- `--bind` 缺端口 ⇒ 非零退出且信息含 `host:port`。

变异真跑：不夹紧 ⇒ 红（原文「每 0ms 重取」）；不给提示 ⇒ 红。

**顺带一条结构级读数**（同一轮扫的，已登记在 I.44，不重复）：`transport/src/config.rs` 里除 `LogConfig`
（17 处引用）外，`ClientEndpointConfig` / `ClientConfig` / `UiConfig` / `MetricsConfig` / `CellrixConfig`
**工作区引用均为 0**；且只有 `CellrixConfig` 被 `ADR-0008:17` 点名 ⇒ 删它会把决策记录变成悬空指针，属 **②**。

### I.46 并行安全的一次现量读数 + 一处**真竞态**（2026-12-12）

**① 单元读数（从仓内文件生成，不手写第二份表）**：`*/tests/*.rs` 共 **74 个目标 / 181 条用例**，
按"污染形状"（能否安全并行）分：

| 形状 | 目标 | 用例 |
|---|---|---|
| **纯净**（无 pty / 子进程 / 端口 / 进程级 env / 固定临时名） | **42** | 106 |
| pty（时序） | 12 | 24 |
| 起子进程 | 13 | 41 |
| 绑端口 | 5 | 14 |
| **改进程级 env** | 3 | 5 |
| 固定临时名 | 11 | 18 |

固定临时名**每个只被一个目标使用**（无跨目标同名）；写死的回环端口只有 `:50061`（真链只读探活，5 处）。
⇒ **42/74 目标可无隔离满并行**，其余按形状分组串行即可（这是读数，不是编排决定）。

**② 读数里抓到一个真竞态**：`transport/tests/uds_test.rs` 两条用例都设
`CELLRIX_HEARTBEAT_TIMEOUT`，取值**不同**（5 vs 1：后者是"1 秒看门狗预算"）。cargo 默认**同二进制内并行**
⇒ 谁后写谁生效，"看门狗 1 秒"那条可能拿着 5 秒在跑（或反之）⇒ 时好时坏。

修：一把 `static ENV_LOCK: Mutex<()>`，两条用例各持一次；文件里写明规矩。
判据：`transport/tests/env_mutating_tests_hold_a_lock.rs`——**凡同二进制 ≥2 条用例且改 `std::env` 的文件，必须声明并持有同一把锁**。
变异真跑：去掉 `lock()` ⇒ 红。连跑三遍 `uds_test` 1.11s 稳定绿。

**③ 这条判据自己错了两次（都记下来）**
- 第一版按裸字符串找 `set_var` ⇒ 把我**解释性注释**里的那串也算了进去（"说明为什么不用它"被当成"用了它"）；
- 加行注释剥离后仍红：我写的是**块注释** `/* … */`；最后补了最小词法剥离（行/块注释 + 字符串）才绿。
⇒ 与 4.11.9·订正 同一族：**判据会读到自己写下的词**；一遍就绿反而可疑。

**边界**：未改任何编排（`tools/gates.sh` 与各仓 CI 原样）；扇出数/分组策略属 **②**，本轮只给读数。

### I.47 「起不来」要说清是**哪个程序**（2026-12-12 · 错误只说症状的第四例）

按 §四 继续扫"错误只说症状"这一族，本轮落点在 **CLI 的输入边界**：

| 输入 | 修前 | 修后 |
|---|---|---|
| `--exec /nonexistent/agent` | `Error: I/O error: No such file or directory (os error 2)` —— **命令名一个字都没有** | `I/O error: 起不了子进程 `/nonexistent/agent`：No such file or directory…（检查 --exec 指的程序是否存在、是否可执行；子进程 stderr 落在 /tmp/cellrix-agent-stderr.log）` |
| `--exec` 缺（stdio 模式） | `--exec required for stdio mode` | 未改（已具名那缺哪个参数） |
| `--socket` 缺（uds 模式） | `--socket required for uds mode` | 未改（同上） |

**判据两向**（`cli/tests/missing_agent_says_which_program.rs`，纯净单元：起子进程一次、无端口/pty/进程级 env）
- 指向不存在的程序 ⇒ 失败信息含**该程序路径** **且**含 `--exec`（可行动）；
- 指向可用程序 ⇒ 仍正常出 `=== Snapshot ===`（包装没把正常路弄坏）。

变异真跑：退回只透 OS 错 ⇒ 红（原文 `I/O error: No such file or directory (os error 2)`）。

**同族已有四例**（都在本卷）：`[action:no-id]` 未派发 · `UNREACHABLE` 具名 · `host:port` 提示 · 本条。

### I.48 `/state` 报「一帧花了多久」；并如实标注一条**测不出来的量**（2026-12-13）

只读面每次请求都要**重连一次 agent**，慢的时候用户应当**看得见**——否则"页面卡"与"上游慢"分不开
（本卷反复的那族：状态必须可见）。

```
took_ms=3
status=ready epoch=0 nodes=5 rows=6
meta: fixture=true hidden=0 dead=0 unbound=0 no_action=0 undeclared=0 (w=100 h=30)
…
UNREACHABLE 那一支也带 took_ms（失败也要报花了多久）
```

**判据**：`/state` 的首行必须是 `took_ms=<数字>`（不是就 panic 并打印全文）；`ms < 60_000` 作为量级粗检。

**变异真跑**：不报 `took_ms` ⇒ 红。
**变异没红（如实记）**：把 `as_millis()` 换成 `as_secs()` ⇒ **仍绿**——快的请求里 `0ms` 与 `0s`
数值相同，量级检查区分不出单位。⇒ **具名局限**：`took_ms` 的**单位**只有量级粗检（>60s 才可疑），
没有可红的单位判据；要真判单位，得造一个**确定慢**的假上游（属另一步，未做）。

### I.49 视口成了参数；顺手量清"这三**并不随视口变**"（2026-12-13）

**改动**：`serve` 增 `--width/--height`（默认仍 100×30），`meta:` 里报的就是**实际用的那组**：

```
--width 40 --height 12   ⇒  meta: … (w=40 h=12)
默认                      ⇒  meta: … (w=100 h=30)
```

**判据两向**：改参数 ⇒ 读数里的 `w=/h=` 跟着变；默认 ⇒ 仍是 100×30（默认行为不变）。
变异真跑：`meta` 里写死 100×30（报名义值）⇒ **红**；把 `state_body` 的视口参数写死 100×30 ⇒ **红**（两条都红在
"读数必须是实际用的那组"这一句上）。

**顺手量出一件更要紧的事**（比 I.44 那句"固定视口"更重）：**`hidden / dead / unbound` 这三个数与视口无关**。
同一夹具下 40×12 与 100×30 的 `meta:` 逐项相同（`hidden=0 dead=0 unbound=0`）。
原因不是"数对了"，而是**breakpoint 的裁剪发生在 TUI 绘制路径（`adapt_manifest`）里，不在布局引擎**；
`serve` 只把**原始 manifest** 交给引擎 ⇒ 引擎从不因视口去区。
⇒ **订正 I.44 的措辞**：不是"两个面可能算出不同值"，而是"`serve` 这一侧的这三个数**根本不受视口影响**"。
要让它受视口影响，得把 `adapt_manifest` 那段抽成共享函数（否则就是第二实现）——属另一步，**未做**。

**同样如实记**：把视口参数喂进 `state_body` 的两条变异都红在同一句上，所以本判据**只证"报的是实参数"**，
**不能**证明"布局真的按该视口算"（那要靠上面的计数差异，而计数差异今天不存在）。

#### I.49·附：一次"只跑了集成目标"漏掉的编译错（2026-12-13）

改 `state_body` 签名后，我只跑了 `cargo test -p cellrix-cli --test serve_is_loopback_read_only`（集成目标）
⇒ **bin 内的单元测试**（`serve.rs` 的 `mod tests`）没被编译，里面还有一个两参数的旧调用。
推到 CI 前没发现，`cargo test --all-features` 一跑就 `E0061`。

修：那一处补成 `state_body(&snap, &manifest, 100, 30)`；随后 `cargo test -p cellrix-cli --bins` 4 绿、
全量 89 目标全绿。

**纪律**（记进交接件时用）：**改公共签名后，`--test <单个目标>` 不足以证明"编得过"**——
被跳过的还有 bin/lib 的单元测试；至少要加一次 `cargo test -p <crate> --bins`（或直接全量）。

### I.50 断点裁剪搬进 `presentation`：TUI 与只读面**同一份**，三数终于随视口变（2026-12-13）

I.49 量出"`hidden/dead/unbound` 与视口无关"，根因是**断点裁剪只活在 TUI 绘制路径**
（`app.rs::adapt_manifest`）。本轮把它搬成 `presentation::adapt_manifest`（纯函数），TUI 与只读面共用：

- `app.rs` 的调用点改成 `crate::presentation::adapt_manifest(...)`（**行为不变**）；
- `serve` 的读数先按本视口 `breakpoint(...)`+`effective_hidden(...)` 裁剪 manifest，再算布局。

**读数（同一夹具，两个视口）**

```
--width 40 --height 12   ⇒  meta: … hidden=0 dead=0 unbound=3 … (w=40 h=12)   ← Tiny 档隐 sidebar+trajectory
默认 100×30              ⇒  meta: … hidden=0 dead=0 unbound=0 … (w=100 h=30)
```

**判据**（`serve_is_loopback_read_only.rs::the_viewport_is_a_parameter_and_is_reported_as_used`）
- 窄视口 ⇒ `meta:` 报 `(w=40 h=12)` **且** `unbound > 0`（视口真的驱动读数）；
- 宽视口 ⇒ 报 `(w=100 h=30)` **且** `unbound=0`（与窄视口形成对照）。

变异真跑：`adapted = manifest.clone()`（不按视口裁剪）⇒ **红**（原文 `unbound=0`）。

⇒ 至此 I.44 那条具名局限**收口**：不是"两个面可能算出不同值"，而是"曾经有一个面看不到断点效果"；
现在两侧同一份函数、同一组数。

### I.51 两个面对"投影"的口径**本来就不同**——把口径与两个计数写出来（2026-12-13）

`/state` 的行来自 `cellrix_ui::rows()`，那是**核心投影**（"状态到底说了什么"），
**不按显示策略过滤**；而 TUI 会跳过**空节点**（`is_empty_node`，"空的不画"）与**被 `when` 挡下的节点**。
⇒ 两个面在这一点上**本来就不同**，读者很容易误读成"少了一个面板"。

```
projection_note: 未过滤(empty=0 when_hidden=0)     ← 默认 100×30
projection_note: 未过滤(empty=0 when_hidden=2)     ← 40×12（Tiny 隐 sidebar+trajectory）
```

**判据两条**
- 纯函数两向：含一个空节点 ⇒ `empty=1`；无空节点 ⇒ `empty=0`（防恒报）；`when_hidden` 参数如实回显、带 `projection_note:` 前缀；
- **接线**（端到端）：窄视口 ⇒ `when_hidden=2`、宽视口 ⇒ `when_hidden=0`（这个数必须由断点算出，不是常量）。

变异真跑：不数空节点 ⇒ 纯函数红；`when_hidden` 恒 0 ⇒ **端到端红**（原文：`窄视口的 when_hidden 必须由断点算出`）。
⇒ 第一条变异只红在纯函数上，第二条必须靠端到端才抓得住 —— **函数对≠接线对**，这条已具名。

### I.52 「显示策略」清单：哪条在共享层、哪条只在 TUI（2026-12-13 · 读数，不改行为）

本卷反复问"两个面是否同源"。这里把**显示策略**逐条落到坐标上，看谁是单源、谁只在某一张面里：

| # | 策略 | 唯一落点 | 谁在用 | 会不会两面分叉 |
|---|---|---|---|---|
| 1 | 空的不画 | `ui/src/widgets/mod.rs:273` `is_empty_node` | TUI 绘制；`/state` 只**计数**（`projection_note`） | 不分叉（`rows()` 是核心投影，按定义**不过滤**） |
| 2 | `when` 条件 | `layout/src/conditions.rs:14` `holds` | 布局引擎（TUI 与 `serve` 都过引擎） | 不分叉（同一函数） |
| 3 | 断点裁剪 | `ui/src/presentation.rs:213/251/231` `hidden_zones`/`effective_hidden`/`adapt_manifest` | TUI 绘制 + `serve` 读数（2026-12-13 搬家后**同一份**） | 不分叉 |
| 4 | 模式档位 | `ui/src/presentation.rs:46` `policy_for` | TUI（`fold_completed_turns`） | 目前只在 TUI 用；`/state` 不涉及**记录** |
| 5 | 相邻同文去重 | `ui/src/widgets/input_box.rs:150` `dedup_by` | **仅 TUI** | 见下注 |
| 6 | 错误行走次级槽 | `ui/src/app/state.rs:277` `is_error` + 绘制分支 | **仅 TUI** | 见下注 |
| 7 | `needs_input` 只画输入行 | `ui/src/renderer.rs:384` `input_only: true` | **仅 TUI** | 见下注 |
| 8 | 记录区 tail 窗口（滚动/虚拟化） | `ui/src/widgets/input_box.rs:149` `take(second)` | **仅 TUI** | 见下注 |

**注（5–8 为什么不算"分叉"）**：这四条作用于**对话记录**（`AppState.chat_history`），而**记录不在投影里**
（真链 `history` 节点只有 `{"history": true}` 标记）⇒ 目前**没有第二张面渲染记录**，自然谈不上分叉。
它们会在**将来真的出现"第二个渲染记录的面"**时成为分叉点——那正是 S1/S3/S4 那个 ② 问题。

**结论（读数，不是规范）**：策略 1–3 已在共享层且**单源**；4 只在 TUI 用、5–8 只对记录生效；
**今天没有"同一策略两处实现"**。将来若开记录面，**必须复用 5–8 或明确声明差异**，否则就是第二实现。

**复现**：按上表坐标 `grep -n`；`/state` 的 `projection_note:` 行给出 `empty=` 与 `when_hidden=` 两个计数（策略 1 与 3 在另一侧的可见形态）。

### I.53 档位策略（`policy_for`）有判据了；并量出"折叠开关**只在展开态可观测**"（2026-12-13）

`fold_completed_turns` 过去**只被 TUI 读、没有任何判据**（抄错一行 ⇒ 用户看到"切档位没变化"）。
本轮补两向判据，顺带量清它的**真实语义**：

**实测（同一份两轮记录，120×40）**

| `fold_completed_turns` | `thinking_expanded` | 已完成轮（旧轮） | 新轮 |
|---|---|---|---|
| true | false | 1 行摘要 | 1 行摘要 |
| false | false | 1 行摘要 | 1 行摘要 ← **两个取值屏幕逐字相同** |
| true | true | **1 行摘要**（被折叠） | 3 行（展开） |
| false | true | **3 行**（展开） | 3 行（展开） |

⇒ 两条事实：
1. **折叠态下这条开关没有可观测效果**（两个取值同屏）——所以"verbose 不折叠"只在用户**展开思考**时才看得出来；
2. 展开态下它**确实**决定已完成轮折不折。

**判据**（`ui/tests/verbose_mode_keeps_completed_turns_open.rs`，两向）
- 纯函数：`compact/standard/detailed` 折叠、**`verbose` 不折叠**；
- 绘制（展开态）：`fold=false` 的行数 **> ** `fold=true`；
- 绘制（折叠态）：两个取值行数**必须相同**（把"折叠态无效果"钉成事实，免得被当回归）。

变异真跑：不折叠已完成的轮 ⇒ 红（`folded=14 unfolded=14`）；`verbose` 也折叠 ⇒ 红；折叠态也展开 ⇒ 红。

**具名**：第 3 条变异（折叠态也展开）红在"两取值必须相同"那句上——它是**反样本断言**，作用是
防有人把"折叠态展开"当修复做进去；这条断言在正常实现里恒真，**不算覆盖**（同 I.52 的口径）。

### I.54 删掉"档位表"里三条**没有消费者**的能力（2026-12-13）

读数（删前）：`step_grouping` / `live_process_detail` / `settled_reasoning_preview`
**工作区引用 0 处**（除 `presentation.rs` 自己），文档与 ADR 也都没提；`fold_completed_turns` 有 **27** 处。

⇒ 按三问（不改行为面 / 可逆 / 有能红判据）判 **①**：删三字段 + `StepGrouping` 枚举，
`policy_for` 只留一条能力；在 `PresentationPolicy` 上写明**规矩**：*加一条档位能力必须同时给出消费者*。

**顺带发现的第二件事（更要紧）**：`presentation.rs` 的单测 `the_table_matches_the_reference_semantics`
原先**正是在断言那三条**——即"**判据在守一张没人读的表**"。删后把它收窄成只剩有消费者的一条，
并在注释里写明为什么收窄。

**验证**：`grep` 三名字 ⇒ 只剩注释里的历史说明；全量 **90 目标全绿**；本仓警告 **0**；
临时把 `#![allow(dead_code)]` 换成 `warn` 编译一次 ⇒ `is never used` **0 条**（没有连带孤儿）。

**遗留（下一格）**：我的 `env_mutating_tests_hold_a_lock.rs` 只扫 `*/tests/*.rs`，
而**库内单元测试**也有人在 `std::env::set_var`（如 `presentation.rs` 的档位用例）⇒ 覆盖不全，已具名。

### I.55 env 锁判据扩到**库内单元测试**（2026-12-13）

上一格留下的口子：`env_mutating_tests_hold_a_lock.rs` 只扫 `*/tests/*.rs`，而**库内单元测试**同样并行、
同样改进程级 env（实测：`ui/src/presentation.rs` 的 **22 条**用例里有 **2 条** `set_var`）。

**改法两处**
1. 判据扫描范围：`crate/tests/*.rs` **加上** `crate/src/**/*.rs`；后者只看 `#[cfg(test)]` **之后**的部分
   （生产代码里的 env 读不是本判据的对象）。
2. `ui/src/presentation.rs` 的 `mod tests` 加 `static ENV_LOCK: Mutex<()>`，两条改 env 的用例各持一次
   （今天就"键不重叠"，但那是靠人记的——`uds_test.rs` 就是新增一条用例后炸的）。

**变异真跑**：删掉 `presentation.rs` 里的 `lock()` ⇒ **红**；恢复 ⇒ 绿。

**自己踩的坑（第三次同族）**：注释里写了"星号斜杠 + tests + 星号斜杠"那个组合 ⇒ **块注释提前结束**、
编译报"expected `;`"。改写措辞后才过——**注释里也不能出现会提前闭合的序列**。

### I.56 三条结构判据的**扫描范围**都有洞；扩到 `live-agent` 后抓到一处**真会 panic 的字节切片**（2026-12-13）

**先量扫描根 vs 仓内 crate**（8 个 crate：cli/layout/live-agent/mock-agent/protocol/transport/ui/web-ui）：

| 判据 | 原扫描集合 | 漏了 |
|---|---|---|
| `no_byte_slices_on_text` | ui/transport/cli/protocol/layout/mock-agent 的 `src` | **`live-agent/src`** |
| `no_vacuous_assertions` | 同上 6 个 crate 的整目录 | **`live-agent`** |
| `painters_do_not_read_the_clock` | 只 `ui/src/widgets` | **`ui/src/grid.rs`**（自述就是"two painters"之一） |

**扩范围后立刻红**（如实记：这是"接线即红"，但不是"永红"——是可修的真缺陷）：
`live-agent/src/main.rs` 的会话标签用方括号区间取 `period_id` 的**前 13 个字节**
（只防越界、不防字符边界）⇒ `period_id` 含非 ASCII 时**一进会话面板就 panic**。已改成按字符取。

**一处被自己否掉的做法**：我先把它加进 `ALLOWED`（理由是"`tail_chars` 作用在 `Vec<char>` 上"），
随后变异**不再红**——因为 `ALLOWED` 是**按文件**豁免的，**整份文件**从此不受保护。
⇒ 改回去：`tail_chars` 也换成不用方括号区间的写法，**不开文件豁免**。变异复跑即红（只红在那行代码上）。

**又一个自指**：修完仍红，因为**我解释性注释里照抄了那个写法**（第 4 次）。注释改成描述性措辞后才绿。

**结果**：三条判据范围补齐（`live-agent/src`、`live-agent`、`ui/src/grid.rs`），**90 目标全绿**、警告 0。

### I.57 扫描范围**从目录推导**，不靠手写 crate 清单（2026-12-13）

I.56 把三条判据的范围补上了，但它们仍是**手写清单**——加 crate 必漏（本轮已漏过整整一个 `live-agent`）。
本轮把范围改成**从仓内真实目录推导**：凡是带 `src/` 的目录就是一个 crate，自动进扫描。

改了三处：`no_byte_slices_on_text`、`no_vacuous_assertions`、`env_mutating_tests_hold_a_lock`。
每处都加一条**自证**：`crates` 为空 ⇒ 红（"没扫到"不得读成"没违规"）。

**变异真跑**
- **新建一个 crate**（`probe-crate/src/lib.rs`，里面一处字节切片）⇒ 判据**自动扫到并红**（`probe-crate/src/lib.rs:2`）；删掉 ⇒ 绿；
- 把推导清单强制清空 ⇒ 红且信息是「推导出的 crate 清单为空 ⇒ 判据失效」。

**没改的一处（具名）**：`painters_do_not_read_the_clock` 仍是"只扫 ui 的绘制者"——它的范围是**语义子集**
（"谁是 painter"），不是"哪些 crate"，所以推导不适用；`grid.rs` 已在 I.56 补进它的清单。

### I.58 判据自己的**切分器**被自证后，抓出两个源文件被静默跳过（2026-12-13）

`no_byte_slices_on_text` 先用 `production_part()` 把 `#[cfg(test)]` 之后的测试代码切掉。原实现是
`text.find("#[cfg(test)]")`——**只要标记在注释里先出现一次，整份文件后面的生产代码就被静默跳过**。

**实测**：全仓有 **5 个** 文件的首个 `#[cfg(test)]` 不在行首，其中 **2 个是生产源文件**：
`protocol/src/intent.rs`（`//!` 说明里提到它）、`transport/src/logging.rs`（行注释）。
⇒ 这两个文件**大半没被这条判据看过**，而判据显示"跑过了、没违规"（"匹配不到东西 ⇒ 恒绿"）。

**改法**：只认**行首**（允许缩进）的标记；配 4 条自证（行首 / 带缩进 / 注释里 / 没有标记）。

**变异真跑**：退回 `find()` ⇒ 自证红；改成"永不截断"（把测试代码也当生产）⇒ 自证红 **且** 真判据红（测试里的区间会误报）。

**结果**：两个文件现在被完整检查，**没有新增违规**（90 目标全绿）。

### I.59 env 锁判据的**三个部件**各有自证（2026-12-13）

上一条 chain 里我说"另外两条判据的切分/过滤没有自证"。实测结果：
- `no_vacuous_assertions` 其实**已有**自证（含"注释里的 `assert!(true)` 不算"）⇒ 不动；
- `env_mutating_tests_hold_a_lock` 的三个部件**都没有**自证 ⇒ 本轮补上，并把阈值抽成纯函数。

| 部件 | 自证（两向） | 变异真跑 |
|---|---|---|
| `strip_comments` | 行注释/块注释里的提及 ⇒ **不算**；真调用 ⇒ 算 | 不剥注释 ⇒ **红** |
| `test_bodies` | 两条用例各切出来；第一条有 `.lock()`、第二条**没有**（判据必须看得到） | 把 `.lock()` 行丢掉 ⇒ **红** |
| `needs_lock(tests, writes_env)` | 1 条 ⇒ 不要求；≥2 条且改 env ⇒ 要求；不改 env ⇒ 不要求 | 单条也要锁 ⇒ **红** |

⇒ 三条变异各自只打一个部件，红的位置正好在对应自证上（不是"一起红、不知道哪坏了"）。

### I.60 判据自证**清点表**：5 条结构判据，0 条缺自证（2026-12-13）

三天里"判据自己烂了"踩过一串（恒红/假红/假指控/错位/空转/自指/覆盖洞）。收口时把它们压成**一张可复跑的表**：

**生成方式**（一次性探针，不新增常驻仪器）：扫 `*/tests/*.rs`，取"读源码目录 + 对 offenders 断言"的文件；
自证判据 = 有第二条用例且**调用纯检测器**或**名字里带 check/catches/splitter/detector**。

```
cli/tests/no_byte_slices_on_text.rs                 tests=3   自证=有
cli/tests/no_cjk_grep_in_terminal_assertions.rs     tests=2   自证=有   ← 本轮补的
cli/tests/no_vacuous_assertions.rs                  tests=2   自证=有
transport/tests/env_mutating_tests_hold_a_lock.rs   tests=10  自证=有
ui/tests/painters_do_not_read_the_clock.rs          tests=2   自证=有
合计 5 条 · 无自证 0 条
```

**本轮补的那一条**：`no_cjk_grep_in_terminal_assertions` 原先**只有"扫全仓"一条用例**（判据自己烂了没人知道）。
把行级检测抽成纯函数 `cjk_search_lines()`，配三向自证：
中文搜索 ⇒ 命中；ASCII 标记 ⇒ **不**命中；**断言失败时打印的消息 ⇒ 不命中**（消息不是判据输入，误伤会让门没人守）。

变异真跑：检测器**永不命中** ⇒ 红；**恒命中** ⇒ 红（且真判据也红：ASCII 标记被误伤）。

**口径提醒（写进表里，防止读成"全覆盖"）**：这张表只覆盖**结构判据**（读源码的那种）；
`tools/*.js|py` 的门工具不在表内——它们各有 `--selftest` 或内置判据，属另一栏，**本表不替它们背书**。

### I.61 `tools/*` 清点（44 个）+ 给唯一“无自测的 CI 硬门”补上自测（2026-12-13）

**清点（一次性探针，生成式，不手写状态表）**：`tools/` 下 44 个条目；其中
`--selftest` 只有 **3** 个（`gate_inventory_check.js` · `surface-count.js` · `version_matrix_check.js`）；
“可红但无自测” 13 个；“CI/gates/登记三处都没提到” 10 个。

**口径提醒（防止把表读成“13 个洞”）**：多数“可红无自测”的是**一次性探针/变异工具**
（`cellrix_mutants.py` · `web_removal_probe.js` · `check_upstream.sh` …），它们**本来就该能红**，
不是门；真值得补自测的是**挂着 CI 红门却没有自测**的那一类 —— 本轮只有**一个**：`warnings_gate.py`。

**补了什么**：把分类抽成纯函数 `classify(stdout, root)`；加 `--selftest`（喂两行合成 `compiler-message`：
一条本仓路径、一条 registry 路径），断言前者进“本仓”、后者只进“外部”；CI 步骤**先跑自测**再判。

**变异真跑**
- 不按路径过滤（外部警告算本仓）⇒ **RED**（本仓 2 / 外部 0）；
- **去掉 `reason` 过滤** ⇒ **RED**（本仓 2 / 外部 1）——为此夹具里放了一条**人工构造**的
  “非 compiler-message 却带 `message.level=warning`”的行（cargo 今天不这么发，但“别的 reason 也带 message”
  正是该滤的；这条只测过滤器，不是预建机制）。

**仍具名（不修）**：其余 12 个“可红无自测”里，`agui_conformance.js` / `l2_*` / `d1_d2_check.js` 等
**未挂任何编排**，属“工具在、没人跑”——清理或接线要 owner 裁（②），本轮只登记。

### I.62 `tools/` 里的"没人跑"分两种：**能跑的被闲置** 与 **跑起来就炸**（2026-12-13）

清点 I.61 说 10 个工具"三处都没提到"。本轮**真的跑一遍**（各 `timeout`，正确取 rc，不经管道）：

| 工具 | rc | 输出首行 | 判断 |
|---|---|---|---|
| `d3_compare.js` | **4** | `UNMEASURABLE: 需要 L2 案卷 JSON` | ✅ 第三态具名 |
| `web_removal_probe.js` | **4** | `UNMEASURABLE: 需要 <events-dir> <d3-baseline.json>` | ✅ 第三态具名 |
| `check_upstream.sh` | 0 | `YES  src=config …` | ✅ 能跑（闲置 = ②） |
| `determinism.sh` | **2** | `[FLAKY] 同环境指纹不一致 ⇒ …不得作为证据` | ✅ 第三态具名（模拟环境） |
| `stub_llm.py --once` | ~~1~~ → **2** | ~~Traceback~~ → `用法: stub_llm.py [端口]（收到 '--once'…）` | ❌→✅ **本轮修** |

**修的那一个**：`PORT = int(sys.argv[1])` 收到非数字就抛 `ValueError` —— 读起来像"脚本坏了"，
实际是"参数用错了"，两者必须能分开（与 `--exec /nonexistent` 那次同族）。
现在：非整数 ⇒ `rc=2` + 用法；越界 ⇒ `rc=2` + 用法；正常 ⇒ 照旧监听（`timeout` 杀出 124 = 在听）。

**变异真跑**：退回 `int(sys.argv[1])` ⇒ `rc=1` + `Traceback（1 处）`；恢复 ⇒ `rc=2` + 用法。

**口径**：这里只判"跑起来是炸还是具名拒绝"。**是否该接线/删除**仍属 ②（owner）。

### I.63 我怀疑的两个脚本**本来就有上限**——判据留下，怀疑撤回（2026-12-13）

上一轮我说"下一格量 `accept_all.sh` / `run_one_cycle.sh` 的超时行为"。**实测（读 + 跑）**：

| 项 | 实得 |
|---|---|
| `curl` 是否带超时 | `run_one_cycle.sh` 全带 `-m 2/3/10/40` |
| 等服务起来 | `for i in $(seq 1 60)` + 超时**具名** `★ FAIL: anaphase 60s 内没起来`，并 `tail -3 svc.log` |
| 子进程收尸 | `trap cleanup EXIT` + 按端口 `lsof -t -i :$port … kill`（B1-p 已踩过"杀子 shell 不杀真进程"） |
| `accept_all.sh` | 无任何循环/无 `sleep`；缺夹具/缺 `agui` 都是 `UNMEASURABLE` 具名，不判红也不判绿 |

⇒ **我的怀疑是推演，被实践推翻**。那就不"修"，改成**留判据防它长回来**：

`cli/tests/scripts_wait_with_a_ceiling.rs`（新增）
- 纯检测器①：`tools/*.sh` 里每条 `curl` 必须带 `-m` 或 `--max-time`；
- 纯检测器②：不得出现 `while true` / `while :` / `until false`（与外部状态无关的无限循环）；
- 自证：两向各三例（`-m` / `--max-time` / 注释不算；`seq 1 60` 不算无限）；
- "一个脚本都没扫到 ⇒ 判据失效"（防空转）。

**变异真跑**：真脚本里去掉一个 `-m` ⇒ **红** 并指到 `run_one_cycle.sh:68`；检测器永不命中 ⇒ **红**（自证）。

### I.64 CJK 判据的范围只覆盖了 `cli/tests` —— 第 3 次"手写范围必漏"（2026-12-13）

`no_cjk_grep_in_terminal_assertions` 原先硬扫 `cli/tests/`。但 **pty 用例不全在 cli**：
`transport/tests` 有 **3** 个 pty 文件（`p3_bridge_pty.rs` 等）——在那里写 `contains("账本")` **原来没人管**。

**实测**（各 `*/tests` 目录的 pty 文件数与 CJK 搜索数）：`cli/tests` 9/14 · `transport/tests` **3**/0 ·
`ui/tests` 0/5 · `live-agent/tests` 0/12 · `protocol/tests` 0/6 · `layout/tests` 0/0。
⇒ 现有 14 处全在 allowed 的非 pty 文件里（判据没漏），但**范围洞是真的**：`transport` 那 3 个 pty 文件不在扫描内。

**改法**：扫**根下所有** `*/tests`；`dirs.len() >= 2` 否则判"范围又漏了"（防空转）；
违规点名带目录前缀（`transport/p3_bridge_pty.rs:17`）。

**变异真跑**
- 在 `transport/tests/p3_bridge_pty.rs` 种一处 `contains("账本")` ⇒ 新范围 **红** 且点名到目录/行;
- 把范围**退回只扫 cli** 再跑同一违规 ⇒ **绿**（证明旧范围确实是洞，不是"反正也不会有人写"）。

### I.65 剩下两条判据的"范围"体检结果：一条是本来的边界，一条是弱下限（2026-12-13）

上一格说"去查剩下还没做目录推导的判据"。**量完，结论不是同一个**：

**① `no_byte_slices_on_text` 不扫 `tests/` —— 这是选定的边界，不是漏**
- 实测 `*/tests` 下现有 **34** 处区间切片，多为 `&text[..20]` 的可读性用法；
- 不扩的理由：测试里的 panic 是**响的**（用例 FAILED、定位清楚），生产里的 panic 是**运行时崩**；
- 处理：把这条边界**写进代码注释**（连同实测数字与"不扩成 34 条豁免"的理由）。
- 但它原来的下限是 `!files.is_empty()`——**扫到 1 个文件也算过关**，等于给"范围悄悄变窄"留门。
  改成 `files.len() >= 20`（实得 60+）。

**② `painters_do_not_read_the_clock` 的语义清单：量过，维持**
- `ui/src` 里"构造 Line/Span"的：widgets 目录 11 个 + `grid.rs`(24) + `renderer.rs`(24) 已在范围内；
- `app.rs` 也有 21 处构造点，但它读时钟是为了**状态**（点击时间戳/心跳/思考计时），不是为了绘制
  ⇒ **有意排除**，写进注释；加 `files.len() >= 5` 下限。

**变异真跑**
- 让 `rs_files` 只收 1 个文件 ⇒ **红**：`只扫到 1 个源文件 ⇒ 范围悄悄变窄了`；
- 不扫 `ui/src/widgets` ⇒ **红**：`只扫到 2 个画家文件 ⇒ 判据失效`。

**注**：两次注释都先被 `*/` 与 `/**` 咬了一口（Rust 块注释**可嵌套**）——已改为行注释。

### I.66 `[cfg:` 有真终端读数了；顺手撞见一条**未识别机理**的 flake（2026-12-13）

**先纠旧记录**：我原以为 `[cfg:` / `[nodes:hidden]` / `[+N]` 都只有离屏读数。
量完：`[nodes:hidden]` **早有**真 TTY 读数（`cli/tests/condition_hidden_reaches_screen.rs`）；
只剩 `[cfg:` 与 `[+N lost:…]` 没有。

**新增** `cli/tests/cfg_marker_reaches_the_real_screen.rs`（真 pty + `live-agent --exec` + 自断上游）
- 坏配置 `CELLRIX_CONV_MIN_PCT=abc` ⇒ 屏上必须有 **`[cfg:1 bad(CONV_MIN_PCT)]`**（名字要带出来）；
- 正常配置 `40` ⇒ 屏上**不得**有 `[cfg:`（常驻就等于没有）。
- 变异真跑：`cfg_note_marker()` 直接返回 `None` ⇒ 第一条 **红**；恢复 ⇒ 绿。

**仍缺**：`[+N lost:…]` 的真 TTY 读数（需窄视口把必活类挤掉）。

---

**同时撞见一条 flake，我三次修都没修掉 ⇒ 如实登记，不假装修好**：
`transport/tests/p3_pty_contracts.rs::c1_signal_forwarding_reaches_the_process_group`

| 条件 | 结果 |
|---|---|
| 单独跑（×6） | 全绿，0.55s |
| **与另两个 cargo test 并发**（×4） | 全红，10s，pane 输出是**空串** |
| **`cargo test --all-features` 单条命令**（cargo 内部并行跑各二进制） | **也会红**（2026-12-13 19:0x 实测） |
| 修①「等 `READY` 再发信号」 | 并发仍红 |
| 修②「`read` 取代 `sleep 30`」 | 并发仍红（且重试也红） |
| 修③「换新 pane 重试一次」 | 并发仍红，两次都空串 |

已把文件**还原**到 HEAD（不留半修）。机理**未识别**；已知事实：并发时读端拿不到任何帧（空串），
而 `READY` 是同一次读里读到的 ⇒ 不是"完全没输出"。下一格若继续，从"并发时 pty 读端是否被抢占"入手。

### I.67 c1 flake 的取证探针：**空串不是 EOF**，但机理仍未识别（2026-12-13）

按"先分开打印退出原因，再谈修法"做的。**一次性探针**（不常驻、不接门、不进验收）：
`docs/observations/2026-12-13/pty-exit-probe.py`（`--selftest` 两向自证：`WouldBlock ≠ EOF`）。

**读数（4 档结局计数 + wait/read 时间差）**

| 场景 | ok | eof | wouldblock | got_int | ms_ready → ms_sigint → ms_eof |
|---|---|---|---|---|---|
| 单跑 ×3（python 探针） | 2 | 1 | 0 | ✅ | 4.1 → 63.8 → 64.2（依轮次 54–65ms） |
| 三个 cargo test 并发下 ×5 | 2 | 1 | 0 | ✅ 5/5 | 4.4 → 63.3 → 63.7 |
| Rust 测试本体（临时插桩，**已还原**）×6 | 5 | **0** | 5–31 | ✅ | 控制组超时得 `acc=""`（wb=30，eof=0） |

**两条硬结论**
1. `Ok(0)`/EOF **不是**这个 flake 的形状：Rust 侧 `eof=0`，python 侧 eof 只出现在"子进程已退"之后；
   而红的时候是**超时**且 `acc=""` ⇒ 空串 = **没读到帧**，不是"读到结束"。
2. 这��� flake **今天复现不出来**了：探针 8/8、Rust 侧 6/6（含跨二进制并发）全绿；
   但同日早先的 4 次全量跑里它 4 次红（每次都是 `""`）。

**外部参考（YB 转述，未验证、不入仓内判据）**：macOS pty master 有界队列，子进程退出后数百毫秒内核丢弃未读数据。
与"并发才红、pane 空串"**可能同形**，但本轮的 eof 计数**不支持**它是主因（Rust 侧根本没出现 eof）。
⇒ 标为**未验证**，不据此改判据、不改测试。

**留下的**：探针脚本 + 上表；**没留**半修（`p3_pty_contracts.rs` 已 `git checkout` 还原，插桩只在本地跑过）。

### I.68 c1 flake 的机理：**spawn 器把环境的"忽略信号"带给了子进程**（2026-12-13 · 结案）

上一格的探针说"空串是超时、不是 EOF"。顺着"信号到底发出去没有"查到根：

**`forkpty` 只做 `setsid`/`login_tty`，不改信号处置** ⇒ 子进程继承父进程的 `SIG_IGN`。
而 POSIX 规定：进入时**被忽略**的信号，在非交互 `sh` 里**忽略且不可 trap**。
⇒ 只要环境把 SIGINT 设成忽略（`nohup` / `&` / `trap "" INT`），`c1` 的命令装了 trap 也永远不响。

**确定性复现（这才是关键读数）**

| 环境 | 修前 | 修后 |
|---|---|---|
| `bash -c 'trap "" INT; cargo test …p3_pty_contracts'` | **红**，5.11s，`""` | **绿** 0.78s |
| 前台 | 绿 | 绿 |
| `nohup cargo test --all-features`（本会话红过 4 次的那个环境） | 红 | **93 个目标全绿 / 0 FAILED** |

⇒ 之前"同日 4 红 12 绿"**不是测试不稳**：红的那些跑都在后台（`nohup`/`&`），绿的那些在前台。
**一条机理解释了两侧全部读数。**

**修法**（生产代码，不是测试 hack）：`Pane::spawn` 的子进程在 `execvp` 前把
`SIGINT/SIGQUIT/SIGTERM/SIGPIPE/SIGHUP` 复位成 `SIG_DFL`——与 `posix_spawn` 的
`POSIX_SPAWN_SETSIGDEF` 同语义（只复位"被忽略的"）。

**常驻判据**：`transport/tests/pty_child_resets_ignored_signals.rs`（单独二进制，避免改全局处置牵连别人）
- 对照组：不改处置 ⇒ 必须绿（防止"测的是别的东西"）；
- 正题：本进程 `SIGINT=SIG_IGN` ⇒ pane 里 `sh` 的 trap **仍要能跑**；跑完还原处置。

**变异真跑**：移除复位 ⇒ 新判据 **红**（8.04s，`""`）**且** 忽略环境下的 `c1` 也红；恢复 ⇒ 双绿。

**+c1 flake 结案**（本会话自登记项，非那五条既有红）：机理已识别、修法在产线、判据常驻。

### I.69 `[+N lost:…]` 也有真终端读数了（2026-12-13）

`[cfg:` 已补（I.66），剩下 `[+N lost:…]` 只有离屏读数。新增
`cli/tests/lost_family_reaches_the_real_screen.rs`（真 pty + 非法配置 + 两档视口）：

- **24 列**：状态栏放不下 ⇒ 屏上必须出现 `lost:`，且被丢的应是 `cfg` 类（非法配置那条）；
- **120 列**：必须保住 `[cfg:1 bad(CONV_MIN_PCT)]`，且**不得**出现 `lost:`（宽屏不该谎报丢东西）。

**变异真跑**：把 `pack_status` 的丢失标记退回只报条数 `[+N]`（不具名哪一类）⇒ 窄屏那条 **红**；
恢复 ⇒ 双绿。**宽屏用例**的作用是防止"窄屏那条靠误报通过"。

至此三类状态栏标记都有真 TTY 读数：`[nodes:hidden]`（I.66 前的既有）· `[cfg:]`（I.66）· `[+N lost:]`（本条）。

### I.70 `tools/` 有了**事实单源**清单，且清单本身被判据守着（2026-12-13）

I.61 清点出的 44 项只活在一次探针输出里 —— 下次要重跑、重猜。按 JW-Zen「事实单源」落成
`tools/README.md`：每项一行（类别 / 是否有自测 / 是否接线 / 处置），外加**不做清单**（克制）。

**类别分布（生成式读数）**：门(有自测) 8 · 门(已接线/无自测) 7 · 可红·未接线 5 · 读数/探针 22 · 数据 2。

**不做清单（写进文件，不只写在报告里）**
1. **不给一次性探针补自测**——探针的产出是读数，读数可在文档复核；给它加自测等于把一次性工具养成常驻仪器；
2. **不按"看着没用"删工具**——`可红·未接线` 的 5 个要先问"谁该跑它"（属 ②，owner 裁）；删除要连带解释它曾在哪次裁决出过力；
3. **不新增常驻仪器**——新需求先看 `tools/` 里有没有现成读数能力。

**守清单的判据**：`cli/tests/tools_inventory_is_complete.rs`
- 目录里出现清单外的文件 ⇒ **红**（清单过期比没有更坏）；
- 清单里点名但文件已删 ⇒ **红**（条目要一起清）；
- 解析器只认表格行（段落里提到的名字不算），且有 `>= 20` 下限防空转。

**变异真跑**：`touch tools/probe_extra.js` ⇒ 红并点名；清单塞一条 `ghost_tool.py` ⇒ 红并点名；恢复 ⇒ 双绿。

**边界**：本判据只守"清单与目录一致"，**不判断**某工具**该不该存在**——那是 ②。

### I.71 人跑工具的**身份**被写全了（谁 / 何时 / 记录什么），并由判据钉住（2026-12-13）

YB 建议把 `可红·未接线` 的几个标成"人跑的验收/体检工具、不删、不接常驻门"，并给每行补「谁 / 何时 / 记录什么」。
**吸收**（判据可红、与我实测一致），**改一处范围**：YB 点名的 5 个与我量到的 5 个**不是同一组**
（YB 那 5 个在 `gate_inventory_check.js` 里登记为"仅本地"， তাই算"已登记"；我量的 5 个是 CI/gates/登记三处全无）。
⇒ 按**实测集合**写，覆盖 9 个"不进 CI/gates"的工具。

**`tools/README.md` 新增一节**「人跑工具（**不进 CI 常驻门**，非阻断）」，每行四列：工具 / 谁 / 何时 / 记录什么。
例：`cellrix_mutants.py` ⇒ owner·周期 ⇒ 存活清单（真盲区与已知不可判分开）进 `docs/observations/<日期>/`，**存活不是红**；
`l2_casefile.js` ⇒ 验收轮开头 ⇒ 案卷路径与夹具版本（`d3_compare` 具名依赖）。

**判据（`cli/tests/tools_inventory_is_complete.rs` 增两条）**
1. 每行必须三列齐全（空/`—` 都算缺）；且**不得**出现在 `ci.yml` 或 `gates.sh` 里；
2. `cellrix_mutants.py` 的 `sys.exit(1)` 只能出现 **1 次**（元检查：白名单吃掉整个维度）。
   存活变硬门 ⇒ 次数变 2 ⇒ 红；把元检查删掉 ⇒ 次数变 0 ⇒ 也红。**这是代理量，故意两边都能红。**

**变异真跑**
- 某行删掉「何时」⇒ 红（`d1_d2_check.js：缺「何时」`）；
- 删掉"非阻断"字样 ⇒ 红；
- 存活改硬门 ⇒ 红（`sys.exit(1)` 出现 2 次）；
- 把人跑工具塞进 CI ⇒ 红（`d1_d2_check.js：出现在 CI 里`）。
  **注意**：这一次我第一次的变异**没应用成功**（锚点 `- name: Checkout` 不存在）⇒ 判据绿。
  按纪律先怀疑变异：改成插在 `steps:` 之后才真红。**"变异没生效 ⇒ 看起来全绿"是今天的第 5 次。**

**边界**：判据只管"身份写全 + 不越界"；**该不该留**仍属 owner（这轮按 YB 建议取"留 + 标身份"）。

### I.72 S1 的三条判据先落地（**当前必然红**，红就是交付物）（2026-12-13）

owner 已批准方向 S1（面进 `run`、只读、只本机、零协议改动），并要求**判据足够再裁**。
所以本轮不写实现，只写"什么叫做完"：`cli/tests/chat_reaches_the_browser_face.rs`（三条，`#[ignore]`）。

| # | 判据 | 绿的条件 | 现状（跑 `--ignored`） |
|---|---|---|---|
| C1 | **两面同源**：屏上的 `[msg:N]` 与面正文里的 `[msg:N]` 集合相等 | 集合相等且非空 | **红** |
| C2 | **开面不干扰生命周期**：能起、能画第一帧、SIGTERM 后**不留监听** | 全成立 | **红** |
| C3 | **三态不得互相冒充**：0 条 ⇒ `empty=1`；有内容 ⇒ 有 `[msg:*]` 且无 `empty=1`；面没开 ⇒ 连接被拒 | 三态可分 | **红** |

**红的原因（先怀疑量具，已核实）**：三条都停在同一步——面没报出端口。直接手跑确认是**功能不存在**，不是判据写歪：

```
$ ./target/debug/cellrix-cli run --mode stdio --serve-port 0
error: unexpected argument '--serve-port' found
Usage: cellrix-cli run --mode <MODE>
```

**关键约定（写进判据，避免实现后改口径）**
- 面必须**在屏上报端口**（`serving=127.0.0.1:<port>`）：人可见 ⇒ agent 必须能按下（同构三层的老规矩）；
- `--serve-port 0` 表示系统挑端口（测试不抢固定端口，避免上一格那种"端口被占 ⇒ 假红"）；
- C1 要求"屏上至少有 1 条消息标记"才继续 ⇒ **空转不能读成绿**；
- C2 收尾查"端口不再监听" ⇒ 防孤儿面把旧事实喂给下一个进程；
- C3 的 `empty=1` 与"连接被拒"必须可分 ⇒ 与 sessions 面板的"取不到 / 0 条 / 有内容"同一条纪律。

**默认跑不受影响**：三条均 `#[ignore]`，`cargo test` 仍 95 个目标全绿；红只在 `--ignored` 下呈现。

**下一步（等 owner 一句"点亮"或"先看契约"）**：实现 `--serve-port` + `GET /chat`，然后按上表逐条点亮；
点亮时每条都要配一次**变异真跑**（例如：面直接读 `SemanticSnapshot` 而不是 `chat_history` ⇒ C1 红）。

### I.73 S1 补了"临时桥"判据 + S4 一页纸（**仍未点亮**）（2026-12-13）

吸收 DS 的两条建议（补标注判据、列 S4 一页纸），**暂不点亮**：边界写着"新增监听面须 owner 签"，
而 owner 的批准是"先写判据再裁"，不是"直接实现"。

**① 临时桥判据** `cli/tests/s1_is_labelled_a_temporary_bridge.rs`（两段，缺一即红）
1. S1 判据文件本身必须同时含「临时桥」与「S4」（意图与判据同址，不靠口头约定）；
2. **任何 `cli/src` 下出现 `serve-port` 的文件**也必须带这两个词 ⇒ 实现落地那一刻自动被管，不靠人记得。

判据自身也走了一次红→绿：先写判据 ⇒ S1 判据文件缺标记 ⇒ **红**；补上"地位：临时桥 / 长期方向 S4"段 ⇒ 绿。

**变异真跑**
- `cli/src` 放一个带 `serve-port` 却不带标记的文件 ⇒ **红**，点名 `cli/src/probe_face.rs`；
- 把判据文件里的两个词**全部**替换掉 ⇒ **红**。
  **自曝**：这条变异我第一次只改了标题两处，文件里另有 5 处 `S4` 仍在 ⇒ 判据绿。
  **"变异没生效 ⇒ 假绿"今天第 6 次**；改成"统计出现次数后全部清掉"才真红。

**② S4 一页纸** `docs/decisions/S4-conversation-into-protocol.md`（不改代码、不改协议）
按实测写清四处改动面：
- 协议字段：不放 `SemanticNode`（那是面板），新增顶层 `conversation: Vec<ChatEntry>`，`#[serde(default)]`；
- anaphase 投影源：`ci144/mod.rs:239 project_snapshot()` + `projection_now()`（`mod.rs:398`）同步，
  调用者 `main.rs:1203/1205`；**且要确认 `AgentSnapshot` 今天是否保留完整对话**（否则 S4 还要求 anaphase 保留对话）；
- 版本协商：`SAP_VERSION`（`protocol/src/sap.rs:18`）是二进制分帧用，**与字段无关**；真正的版本锚是
  anaphase 的 vendored pin 注释（`cellrix-protocol @ 21d13d4`）⇒ S4 必须升 pin，并补一条"新旧形状互读"判据；
- 两面一致性：S1 的 C1 判据**跨阶段复用**（事实源从 `chat_history` 换成快照字段），这正是 S4 的好处。

**还需 owner 两句**（写在那一页纸第 6 节）：① loopback 面是否算"开面"（豁免确认）；② 顺序 `先 S1 后 S4` 还是 `直接 S4`。

### I.74 记忆层实测：「对话」今天**没有实体**；身体却**在临时保管**对话（2026-12-13）

按 owner 的定位（anaphase = 身体，只留行动日志；对话 = 记忆，归 helix-mind）去查了两处**代码**（不是文档）：

| 问题 | 实测 | 证据位置 |
|---|---|---|
| 记忆层有「对话」实体吗？ | **没有会话边界**：有 `NodeType::L0..L3` 与 `struct Node`，但 `session_id`/`conversation_id`/`dialogue_id` 在 core/api/storage **零命中**；也没有"对话写入 L3"的路径（写 L3 的全是 sunset/digest/hibernate 归档方） | `helix-mind/crates/helix-mind-core/src/graph.rs:11`、`:163`；`storage/src/engine.rs:411`（只有 `get_nodes_by_type`） |
| 身体保留对话正文吗？ | **保留了**：会话事件流有消息级事件 `UserMessage`（人的原话，脱敏写）、`Attempt`（模型输出，脱敏）、`AssistantReply`（该周期最终答复） | `anaphase-helix/src/session_events/types_and_stream.rs:16-52` |

⇒ **冲突**：定位说"身体不是记忆"，实测是"身体正在临时保管对话"。这决定了 S4 的两条路（见 `docs/decisions/S4-conversation-into-protocol.md` 第 2 节重写）：
- **S4a**：投影源 = 身体的消息级事件。快，但把冲突**固化**（协议层桥，与 S1 同类）；
- **S4b**：记忆层先长出会话实体（+ 谁写记忆），投影源改为记忆层。正途，跨两仓。

**新增判据** `cli/tests/s1_removal_loses_no_conversation.rs`（`#[ignore]`，跨仓测量）
三态：记忆层有会话实体 ⇒ 绿（正途）；**只有身体在保管 ⇒ 红**（放错层，不是"丢"）；两边都没有 ⇒ 红（真丢）。
兄弟仓不在场（CI 单仓）⇒ 打印 `UNMEASURABLE` 后跳过——**不得读成绿，也不得读成红**。

现状：**红**，消息为"长期对话事实源只在身体里 ⇒ 不合法（身体≠记忆）"。

**变异真跑**
- 给记忆层 `Node` 临时加 `session_id` ⇒ 判据**绿**并打印"由记忆层投影（正途）"；还原 ⇒ 红。
- **自曝（今天第 7 次"变异/量具"出错）**：该判据第一版把"文件里出现 conversation 这个词"当证据，
  `anaphase/src/main.rs` 的**注释**里恰好有 conversation 与 persists ⇒ **假绿**。
  改成"去注释 + 只看消息级事件类型 + 递归子目录"后才真红。旧版还漏了递归（事件类型在 `src/session_events/` 子目录）。

**生命周期写死**（DS-3 吸收）：S1 判据文件里写明「仅在验证期间有效 · **拆除条件 = S4 或记忆层能提供对话事实源** · 拆除后两面由同一快照渲染」。
判据同步加严：`临时桥` + `S4` + `拆除` **三个词缺一即红**（没有退出条件的临时等于永久）。

### I.75 TUI 后门清单（只读）：**5 条后门，3 条踩记忆红线**（2026-12-13）

口径：同构 = 「TUI 与 WebUI 只读同一份 `SemanticSnapshot`」⇒ 画在屏上却不在投影里 = 后门。
逐条 grep 绘制路径读的字段 + 回查 `protocol/src/snapshot.rs`，**每条带 `文件:行`**。
清单：`docs/observations/2026-12-13/tui-backdoors.md`

| # | 屏上内容 | 字段 | 性质 | 判定 |
|---|---|---|---|---|
| 1 | 对话正文 | `state.chat_history()`（`app.rs:1030/1319/1435`） | **记忆** | 后门·红线 |
| 2 | 最后答复/失败行 | `state.last_response()`（`state.rs:101`、`writers.rs:57/171`、`app.rs:1438`） | **记忆** | 后门·**独立来源**（非派生 ⇒ 堵 1 它仍在） |
| 3 | 模型私有推理 | `thinking_tail`/`thinking_chunks`（`app.rs:74-77` 定义、`878-894` 写、`1429` 渲） | **记忆** | 后门·红线最重 |
| 4 | ProveTrack 时间线 | `state.prove_track().entries`（`widgets/prove_track.rs:38-50`） | 行动日志 | 后门·内容合法 |
| 5 | 错误/连接状态 | `state.error()`（`state.rs:116`、`app.rs:1328/1524/1542`） | 行动日志 | 后门·内容合法 |

**已核对不是后门**：面板/指标/语义树/焦点（走 `state.snapshot()`，`app.rs:1413/1695`）；
侧栏会话分支（来自快照节点 `sessions.branches`，`app.rs:523-527`）；
`input_buffer`（**发送后清空**，`handler.rs:118/474`，不缓存上次内容）；
`chat_scroll`/`think_expanded`/`think_scroll`/`session_sel`/`chat_focused`（下标与开关，不携带事实拷贝）。

**直接回答 owner 的问题**：`protocol/src/snapshot.rs` 里 `chat`/`thinking`/`response` **零命中** ⇒
投影里没有对话；TUI 能显示是因为 1/2/3 三条后门直读 `state` ⇒ **WebUI 是对的，TUI 是破口**。

**本轮只读**：未改一行绘制代码、未写判据（等 owner 看清单再定 (b)(c)）。

### I.76 封后门（1/2/3）：数据源换成投影，形状不动，屏上具名（2026-12-13）

**改法**（形状保留 + 读取路径立即改）
- `presentation` 新增**唯一入口**：`conversation_from_projection()` / `last_response_from_projection()` /
  `thinking_from_projection()`。今天一律返回"无"（`protocol/src/snapshot.rs` 没有这些字段）。
- `app.rs` 绘制路径不再直读 `state.chat_history()` / `last_response()` / `thinking_tail`，
  改为走上面三个入口 ⇒ 记录区不再有后门数据。
- 新增 `App::unprojected_marks()`：**三态**——投影有内容⇒不标；本地有、投影无⇒具名；两边都无⇒不标。
  标记进**状态栏**：`[chat:unprojected]` / `[response:unprojected]` / `[thinking:unprojected]`。
- `thinking_chunks > 0` 也算"收到过推理"（尾巴可能已被轮次收口清空，但"发生过"必须说出来）。

**试过又撤回的两处（都留了理由）**
1. 标记先放**必活类**（`is_must_keep`）⇒ 30 列下 `lost:` 名单变长、把状态栏自己撑爆，
   实测出现 `[+11 lost:confirm,l`（半截标记）。⇒ 撤回必活，改由 `[+N lost:…]` 兜底点名。
2. 标记画在**记录区顶部** ⇒ 该槽 `input_only` 时记录区不由它渲染 ⇒ 标记根本不上屏。⇒ 改装到状态栏。

**判据变化（诚实记录）**
- `render_on_demand_tests::the_process_max_rows_setting_reaches_the_expanded_thinking_block`
  ⇒ 改写成 `thinking_from_the_local_mirror_is_not_drawn_but_named`（两向：THINK_A..E 不得出现；
  `[thinking:unprojected]` 必须出现）。**具名缺口**：`process_max_rows` 作用到思考块的规则在 App 级已不可达，
  需要"带活跃轮次的部件级夹具"才能继续测——本轮未补。
- `cli/tests/chat_geometry_agrees_in_the_fixture.rs` ⇒ `#[ignore]`，理由具名（App 级不可达；
  几何规则由 `ui/tests/assembly_cost_reading.rs`、`history_text_is_drawn_once.rs` 部件级覆盖）。
- 状态栏两个既有判据保持绿：`every_status_marker_stays_fully_visible` 夹具宽度 80→200（主题是"计数不被截断"）。

**读数**：`cargo test --all-features` ⇒ 98 个目标全 ok / 0 FAILED（1 条按具名理由 ignore）· 警告 0。

### I.77 收口完成：封完 5 条后门 + 同构判据 + CI-144 提议一页纸（2026-12-13）

**收口清单状态**

| # | 项 | 状态 |
|---|---|---|
| 1 | 封 1/2/3（chat_history / last_response / thinking_tail） | ✅ I.76 |
| 2 | 封 4/5（prove_track / error） | ✅ 本轮 |
| 3 | 同构判据常驻（部件层禁直读 + app.rs 棘轮 + 五路入口前提） | ✅ 本轮（4 条） |
| 4 | CI-144 `conversation` 字段提议一页纸 | ✅ 本轮 |
| 5 | S1 暂停 + 拆除条件写死 | ✅ I.73 |
| 6 | 交接与读数收口 | ✅ 本条 + HANDOFF |

**封 4/5**：`presentation::prove_track_from_projection()` / `error_from_projection()`（今天返回"无"），
绘制路径改走它们；新增 `[prove:unprojected]` / `[error:unprojected]`。形状一行未动。

**同构判据** `cli/tests/isomorphism_no_fact_reads_in_the_paint_layer.rs`
- 部件层（`ui/src/widgets` 下全部）不得直读 5 类事实字段；
- **app.rs 棘轮**（更新+绘制合体，不能一刀切）：直读行数不得增长，基线
  `chat_history:4 / last_response:2 / prove_track:6 / error:2 / thinking_tail:7`；
- 正向：五路 `*_from_projection(` 必须都在；
- 检测器两向自证。变异：绘制处加一行直读 ⇒ 红（`5 > 4`）；部件里出现直读 ⇒ 红并点名行号。

**CI-144 提议** `docs/decisions/S1-CI144-conversation-field-proposal.md`
：`conversation: Option<Vec<ChatEntry>>`（`seq/role/text`，`serde(default)`）· 不升 `SAP_VERSION`
（分帧用；版本锚是 anaphase vendored pin `@ 21d13d4`，加字段要同时升）· 两面判据**已在等**
· **写方 = 记忆层**（身体侧三件记忆内容须先处置）· Cellrix 接入代价 = 改一个函数。

**已知具名缺口（不阻塞 Helix-Mind）**：App 级几何读数（`chat_geometry_agrees_in_the_fixture` 已 ignore）、
`process_max_rows` 作用到思考块的规则（需带活跃轮次的部件级夹具）。

**读数**：`cargo test --all-features` ⇒ 99 目标全 ok / 0 FAILED · CI 502 绿 · 警告 0。

### I.78 批 1 第 2 件：App 级几何缺口的**只读测量**（2026-12-15）

**测量**（只读、命令与读数都记）：
```
cargo test -p cellrix-cli --test chat_geometry_agrees_in_the_fixture -- --ignored
```
⇒ 结果：**0 AGREE**，4 帧 `[chat-geom] verdict=SKIP reason=no_messages_in_this_draw idxs=[]`（12.04s）⇒ 测试 panic「本次未执行」。

**缺的是什么（现在有实测，不再是断言）**：记录面板**画了**，但 `ChatUiState.history` 空 —— 因为封后门后它来自
`presentation::conversation_from_projection(snapshot)`，而 `SemanticSnapshot` **没有 conversation 字段**。
⇒ **App 级几何读数要恢复，前提就是"对话成为协议事实"**（与 S1/S4 同一个触发点；`after-helixmind-lands.md` 那条清单未触发）。

**处理**：**维持 `#[ignore]`**（原因已在测试注释里具名）；**不新建夹具**（没有可喂的事实源之前造夹具＝徒劳）；
几何规则本身仍由**部件级**判据覆盖：`ui/tests/assembly_cost_reading.rs` · `ui/tests/history_text_is_drawn_once.rs` ·
（本轮新增）`ui/tests/thinking_max_rows_is_a_widget_rule.rs`。
**未改行为、未改历史数据行、未合并批 1 与批 3**。

### I.79 批 1 收尾：全量自证 + 两处实况（2026-12-16）

**读数**：`cargo test --all-features` ⇒ **100 个目标 ok / 0 FAILED**（99 → 100，多了本轮新增的 `thinking_max_rows_is_a_widget_rule`）。

**批次自证途中撞见两件事（都只登记，不推机理）**
1. **`pty_child_resets_ignored_signals` 在满载并行时偶发空串**（单独跑 1/1 绿）⇒ 加了「换 pane 重试一次」并在第一次失败时 `eprintln`（与 c1 同一族：**空串 = 没读到帧 ≠ 信号没到**）。提交 `eaebc80`。
2. **`a_non_loopback_bind_is_refused` 卡住 >60s**，直到手动 `pkill -f "cellrix-cli serve"`（当时有 9+ 个**前几次被 kill 的测试运行留下的 `cellrix-cli serve` 子进程**）后才继续 ⇒ 卡住的直接相关性**已观测**，机理**未识别**；
   教训：**杀测试运行不会杀它的子进程**（`KillOnDrop` 只在正常 drop 时跑）⇒ 下一次满载自证前先清残留 `cellrix-cli serve`，并考虑给 serve 测试加"按端口/名字清残留"的前置。

### I.80 批 2 起手 + 三条口径更正（2026-12-16）

**① 批 2 起手（注释/清理，零产品行为风险）**：`cli/tests/serve_is_loopback_read_only.rs` 加 **`reap_orphan_serve()` 前置**
—— `pgrep -f "cellrix-cli serve"` → `ps -o ppid=` → **只杀 `ppid == 1` 的孤儿**（不碰本次运行里并行测试自己的 children），
在每次 `spawn_serve_with` 开头调用。提交见下。⇒ 满载自证**不再依赖手动 `pkill`**。

**② 重试量具补自证（变异真跑）**：把 `transport/src/pty.rs` 的子进程信号复位**删掉**跑
`pty_child_resets_ignored_signals` ⇒ 两次 attempt 都空串（`[sigreset] attempt 1/2 空串`）且**终判红** ⇒
「换 pane 重试一次」不是静音仪器；读法「空串 = 没读到帧 ≠ 信号没到」保留、不推机理。恢复 ⇒ 绿。

**③ 口径更正（append，不重写）**
- 全量自证读数写：**「100 目标 ok（前置：清理残留 serve 子进程后）」**——不冒充满载稳定绿；
  `100` 是**测试目标数**，不读成判据绿数；`cargo test` 绿 与 **`--strict` 红（3 字段缺退休日期）** 分列报；
- 之前写「未改行为」应为「**未改产品行为**」（`eaebc80` 动的是测试实现，不是产品）；
- **K15/K14 = DSH 对话界面地基、自治可直接开工**（不是 helix-mind 侧栏）；**M5 摘面 = 执行序 ∥ 可并行**；
  **G5 (c)** 另起只读一轮，**(a)** 才属链-6 七要素 + 人类签。上一轮我写的「下一格可选」框法**撤回**。
- **App 级几何**维持 `#[ignore]`：具名理由 = 缺 `SemanticSnapshot.conversation`（记录面板画了但 `history` 空）；
  `0 AGREE / 4 SKIP` 只是读数；复现：`cargo test -p cellrix-cli --test chat_geometry_agrees_in_the_fixture -- --ignored`；
  不静默解除、不改历史数据行。

### I.81 K11 / K13 授权项：**消费者已不存在**（只读测量 · 2026-12-16）

授权：K11 补 metering 事件入词表（含 K13 丢弃诊断计数）。**先量对象还在不在**：
| 事实 | 读数 |
|---|---|
| K11 的装配层消费者 | `Cellrix/web/assets/event_family.js` · `prove_track.data.js` ⇒ **`web/` 已于 `725c66f`（t4：web/ 真删）整目录删除** ⇒ **消费者不存在** |
| K11 的守卫测试 | `Cellrix/web/tests/wordlist_parity_test.js`（ADR-0026 那句"由它守着"）⇒ 同上，**已不存在** |
| 代码词表 | `anaphase-helix/src/session_events/types_and_stream.rs:82` 有 `EventType::Usage => "assistant/usage"` ⇒ **已在词表** |
| 文档词表 | `anaphase-helix/docs/decisions/ADR-0026-session-event-stream.md:44` 已列 `assistant/usage`，标「词表 1.1.0（2026-09-15）起」 ⇒ **文本也不落后** |
| K13 的装配层诊断计数 | 同一装配层（`accept()`/`rejections()`）⇒ **随 web/ 一起没了** ⇒ 无对象可改 |
⇒ **本轮授权在这两个条目上无对象可做**（不是"做了"，也不是"销红"）：**K11/K13 的登记行不改、不销**；
仅记录"消费者已删除"这一事实（`725c66f` 可复现：`git show --stat 725c66f | grep web/`）。

### I.82 WebUI 不是同构：**它只有文本行，没有 TUI 的帧**（owner 验收打回 · 2026-12-16）

**owner 实测判词**：「TUI 起码有个形状；WebUI 连个形状都没有；感觉和 TUI 的关系不是碳硅同构」。
**根因（实测）**：`cli/src/serve.rs` 的 `/state` 用的是 `cellrix_ui::rows(snap)`（**核心投影的行文本**，每节点一行 `label | body`），
页面是 `<pre>` 直接贴这段文本 ⇒ **没有布局、没有面板、没有颜色/边框/状态栏** —— 那不是 TUI 的第二绘制者，是投影的 `cat`。
而 TUI 走的是 `Renderer::render(frame, …)`（`ui/src/renderer.rs:153`，ratatui 组件树 + 布局 + 主题）。

**路线（判据先行，一步步来；不改"只读、只回环"边界）**
| 步 | 内容 | 判据（能红） |
|---|---|---|
| **W1** | **同帧判据**：给 ui 一个无头入口 `render_frame(snapshot, manifest, w, h)`，用 `ratatui::TestBackend` + **同一个 `Renderer::render`** 画出 TUI 那一帧 | 与 TUI 实拍帧**逐格相同**（字符 + 前景色）；变异：把 serve 换回 `rows()` 文本 ⇒ 红 |
| **W2** | `serve` 增 `GET /frame`（HTML 网格：等宽、逐格 `span` 带前景色；`/` 改用它；`/state` 保留为纯文本投影以便对账） | `/frame` 的字符网格 == `render_frame` 的 `Grid`；`/state` 仍逐字 == `rows()`（既有判据不破） |
| **W3** | 状态栏也进帧（must-keep 标记、`[cfg:`、`[+N lost:…]`、`[chat:unprojected]` 等），与 TUI 一致 | 窄屏下与 TUI 状态栏同字 |
| **W4** | 只读边界不变：无 POST、无写操作；`Host` 钉住、只回环（既有 7 条判据继续绿） | 既有判据逐条不破 |

**不做（这回不做，别把它当同构）**：不把 DSH 的布局/文案照搬（类似不照抄）；不做假数据填版式；
**对话区**仍等 `conversation` 字段进投影后才能有内容（现在是 `[chat:unprojected]`）。

### I.83 W1/W2 修正 + owner 补两条要求（2026-12-16）

**我自查后的修正（上一版只画 2 个面板 + 底部截断）**：`render_frame` 对齐 TUI 调用层——
高度先扣掉图例行（TUI 传 main_area），并且 **传 `chat_state`**（对话/输入面板靠它）⇒ 现在**五个面板全齐** + 图例行，实测剥标签后：
`┌ System State ┐┌ [ 对话 ] ┐`、`┌ [ Send ] ┐`、`┌ 工具 ┐┌ Trajectory · 已折叠 ┐`，31 行、不截断。
判据：`serve_is_loopback_read_only` **9 passed**（页面改嵌 `/frame`，旧断言「只拉 /state」按 W2 改写）。

**owner 补充两条要求（登记，未做）**
| 项 | 状态 | 方向 |
|---|---|---|
| **互动**（鼠标点击/输入框无反应） | **未做** | WebUI 现在是**只读**（无 POST）⇒ 点击要能落到动作 = 需要一条**受控写路径**（属 ②：鉴权口径 + 允许的动作白名单）——先做**只读侧的动作面**：把 `[action:N has-id]` 按钮渲染出可点区域 + 客户端只发 `GET /action?id=…`（仍是只读？不行，动作=写）⇒ 要 owner 裁"WebUI 允许写动作"的边界 |
| **自适应屏幕**（画面没随窗口变） | **未做** | serve 的 `--width/--height` 是固定参数；要做 **viewport → 布局**：页面报 `window.innerWidth/innerHeight`，`/frame?w=&h=` 走 `presentation::adapt_manifest` 断点裁剪（同 TUI 的断点语义）⇒ 小屏也能看。判据：改 w/h ⇒ 断点裁剪生效（与 TUI 同一函数） |

### I.84 路线改向：**薄层服务面 → 原生 Web 聊天前端**（2026-12-16 · 撤回 `/frame` 为主题）

**判词（owner）**：WebUI 要的是 **Web 原生的对话体验**（像 DSH：时间轴 / 过程行挂消息 / 输入贴底 / 流式 / 可交互），
**不是把 TUI 的字符帧搬进浏览器**。`/frame`（逐格 span 的 HTML 网格）＝**模拟 TUI** ⇒ **降级**：只留在"终端模式"，
**不作 WebUI 主线**。TUI 的岗位：**特殊环境（无浏览器/SSH）+ 给 Agent 看（人和模型指着同一格）**。

**信息结构（与 TUI 同源，不另算一份）**：一条时间轴 + 三层
| 层 | 内容 | 来源（同一份事实） |
|---|---|---|
| 主体 | 对话时间轴（流式逐段） | 投影里的对话（**今天空**：`[chat:unprojected]`，除非 `conversation` 进协议） |
| 附属 | 过程：思考/工具/命令（折叠 1 行/条，展开限高+内滚） | 现有 `blocks` 语义（`thinking_tail`/工具 tags/轨迹）——**今天的真实数据在 `ui` 侧** |
| 状态 | 读数（三灯 / 来源 / 计数 / 传感器 / must-keep 标记） | `/state` 已有口径 |

**薄层服务面（新主线，两步）**
1. **数据面**：`GET /api/state`（JSON，结构化）——`{status, messages[], process{thinking,tools,trace}, actions[], meta}`；
   **判据**：每个字段都能追溯回同源投影（不前端自算）；`messages` 空时必须给出 `unprojected:true`（**不伪造对话**）；
2. **动作面**：**受控写路径**（仅在 owner 给口径后做）：`POST /api/action {id, payload}`，
   只允许 **manifest 里已声明**的 `action_id`（同构三层那条判据），凭据/口令按 owner 口径。

**前端（原生 Web，不照抄）**：时间轴为主滚动区；过程行挂在消息里（折叠摘要取"最新完成段落首行"+ 用时；展开限高内滚）；
输入框贴底同宽；流式逐段（SSE 或轮询增量）；**展示策略表**四档（`compact/standard/detailed/verbose`，渲染器只读字段）；
配色/排版用我们自己的词表与样式——**借形状，不借名号文案**。

**前置（硬）**：对话正文进投影 = `SemanticSnapshot.conversation`（未定）⇒ **主体层今天只能是空的 + `[chat:unprojected]`**；
过程层/状态层今天有真实数据，可先做（"没对话也能看过程"）。

### I.85 链-6 例外审批提案：**serve face 动作转发（POST /api/action）** —— 批 3 · 待 owner 签

**先撤回我上一轮的越位**：我曾写「动作面不需要新批 / 按既有桥接上即可 / 下轮直接做」。**撤回**。
**分轴登记（两轴不得揉成一句）**：
- 轴 A = **CLI 既有动作桥**（`cellrix-cli action` · `connect` + `send_action` · `stdio` 写 agent stdin）—— 既有、不在此次范围；
- 轴 B = **`serve` 这个 HTTP face 的路由集** —— 受**禁令 2** 约束（新增 route 须登记制 + 人类确认）⇒ **加 `POST /api/action` = 新 route + 改判据形态 ⇒ 批 3 + 链-6 例外审批七要素 + owner 签**。
- 「同一条 send_action」「不扩大攻击面」**只作补偿控制材料，不作登记门豁免**。

**三项直核坐标（只登记，不动实现）**
| 项 | 坐标 |
|---|---|
| 路由集现状 | `cli/src/serve.rs` 的 match 只有 `/`、`/state`、`/api/state`、`/frame`，其余 `_ => 404` |
| 明禁写入口的判据 | `cli/tests/serve_is_loopback_read_only.rs` 的 `the_state_route_serves_the_same_rows_as_the_grid_and_nothing_else`（断言页面只读、无写） |
| 「只读界面（半成品）」自报 | `serve.rs` 的 page/snapshot 文案 + 同一测试的断言 ⇒ **同源具名边界；`readonly` 不是实现缺陷** |

**例外审批七要素（覆盖：禁令 2「可消费/展示既有已登记面，禁新端口/route/代理/常驻进程」）**
| 要素 | 内容 |
|---|---|
| 触发条件 | 用户要 WebUI 能**发消息/批准动作**（DSH 式交互）；观测到「点击有反应但输入不可用」 |
| 人类确认 | owner 已授权「serve face 动作转发走链-6 例外审批」（本轮）；**签七要素后**才动实现 |
| 补偿控制 | 只回环 + `Host` 钉住（既有）；**白名单 = `CapabilityManifest.actions`**（未声明 ⇒ **403 具名**）；复用 `protocol/src/action.rs` 的 **`ActionRequest{action_id, parameters, view_hash}`**（不自造 `{id,payload}`）；`SecurityClass::Critical` 须 HITL/lease 口径；不新造鉴权/限流机制 |
| 替代策略 | 不做动作转发时：只读动作预览（已做，零写） |
| 上下文参数 | 当前 manifest 只有 `send_message`（declared）；`view_hash` 取自投影 |
| 人类签署者 | owner |
| 日落日期 | 待 owner 给（未给前不生效） |
| 回退条件 | 出现越权动作/未声明 action 被执行 ⇒ **自动回退**到只读面（禁 POST）；一处硬前提失败即回退 |
| 不对称性 | 收窄（关掉 POST）可自动执行；扩大（新增 action 面）必须人工批准 |
| 风险接受 | owner |

**签后（批 3）才做的实现与判据（先红后绿）**
- 契约测试（会红）→ 实现 → 变异：`POST` 已声明 action ⇒ **agent 侧真收到（事件流/回执）**——须**外部读数**，不得用 HTTP 200 自证；未声明 ⇒ 403；无/坏 action_id ⇒ 403；每日志/自报「只读」断言**一并列入本次审批范围内的改写**（不静默改、不与批 2 合并）；
- 页面：输入框可打字、回车/「发送」即发（UI 侧读数）；
- 每条判据带 `/// Mutation:`。

### I.86 **I.85 撤回**：WebUI 发送框 = 既有 face 接既有动作桥，**不是破例**（owner 裁定 · 2026-12-16）

**撤回 I.85 全部审批栏**（七要素 · 日落日期 · 到期自动失效回退只读面 · 不自动延长 · 扩大覆盖须人工批准 · 人类确认栏）——
**禁令 2 未被覆盖**：TUI 有发送框，WebUI 是**同一动作面的第二个前端**；接既有动作桥（`cellrix-cli action` /
`connect+send_action` / `stdio` 写 agent stdin）属**正常功能补全**。**不留「待签」、不养新待裁项、不写临时通行证**。

**「不构成覆盖」≠「放行新面/跳过判据」——四条写死**：
1. **禁令 2 依旧生效**：禁新端口/route/代理/常驻进程，承载登记制；本次只是「接既有桥不扩大攻击面」的读法澄清；
   新增 route 仍逐条登记，面计数一变即需 owner 另裁；
2. 活判据 `the_state_route_serves_the_same_rows_as_the_grid_and_nothing_else` 与 `serve.rs`「只读界面（半成品）」自报 /
   `readonly` 输入框 = **同源具名边界**，随功能补全**正常演化**：**会红契约测试 → 实现到绿 → 变异验伪**（属**批 3**，不静默改、不与批 2 合并）；
3. 原「补偿控制」栏 → **实现约束（照旧有效）**：只回环 + `Host` 钉住；白名单 = `CapabilityManifest.actions`
   （未声明/无/坏 `action_id` ⇒ **403 具名**）；复用 `ActionRequest{action_id, parameters, view_hash}`（`protocol/src/action.rs`，不自造 `{id,payload}`）；
   `SecurityClass::Critical` 须 HITL/lease 口径（当前无对应 action ⇒ 只登记契约、不写「已验」；**新增 Critical action = 扩大覆盖 ⇒ owner 另裁**）；
   不新造鉴权/限流机制；
4. **读数要求**：`POST` 已声明 action ⇒ **agent 侧真收到（事件流/回执等外部读数，不用 HTTP 200 自证）**；
   页面可打字、回车/发送即发（UI 侧读数）；一次一件、单独 commit / 单独回执。

**K16(M3/M4) 安检门（owner 裁定）**：允许翻执行态，但**排最后一格**；测试期保持**观察模式**。
翻前两个硬前置：① **被拦请求具名可读**（谁/哪条规则/为什么，落既有审计链；用观察模式 + 全量审计 + `/v1/audit` 同源双态，不新造机制）；
② **可回退**（配置/effect 切，一键退回观察模式，不是删代码、不是到期自动拆）。
**不得无声拦**（静音仪器：分不清「没发生」与「被拦了」）。其余测试/读数/证轨跑完之前**不动这一格**。

### I.87 量具挂死 · 隔离读数（2026-12-16）

**状态定性**：全量 `cargo test --all-features`（默认并行）= **不可测（挂死）**——不是绿、不是判据红、不是批 2 收口、不是批 3 放行。

**读数（各自口径分开写，不混）**
- `serve_is_loopback_read_only` 单 target：**12 passed**（单 target 读数，非 100 目标数）；
- `transport/tests/*` **14 个 target 逐个单跑（`timeout -k 5 60`）**：全部 ok（`anaphase_live` 单跑 **27.41s**，`ci144_anaphase_live` 0 passed / **1 ignored**）；**单跑无挂死**；
- **`cargo test --all-features -- --test-threads=1`**：**100 个 `test result` 行、0 FAILED、跑完**（单线程跑通 ⇒ 只证明「并行是触发条件」，**不恢复全量绿、不收口批 2**）；
- **事实**：单线程跑完后**仍存在**孤儿 `cellrix-cli serve --mode stdio --exec /bin/false --bind 127.0.0.1:0` ⇒ 该 child 的泄漏**不是并行/被杀导致的后果**（至少单线程也有）。定位未做，不推机理；
- 线索②：若挂死发生在 `cellrix-transport` 二进制内 ⇒ **挂死路径上无 reaper 覆盖**（只登记，不改 reaper、不扩地盘）。
- 定性收窄：`anaphase_live`（27.41s）= **跨仓驱动面 + 长时读数**（ECOSYSTEM §0.2 / I5；ECOSYSTEM 6bd69e6 为 12-06 快照 ⇒ 坐标可用、状态读数不可用，归类**待直核**，不写「它就是挂死原因」）。

**I.87 续（2026-12-16）**：孤儿来源已定位 = `an_unreachable_agent_is_named_instead_of_faked`
里 `drop(child)`（`std::process::Child` 的 drop **不杀进程**）⇒ 改包 `KillOnDrop`（`d186a79`，仅测试改动）。
改后**默认并行**全量 `cargo test --all-features`：**100 `test result` 行 / 0 failed / 0 FAILED / 无残留 serve 进程**。
（读数口径：100 是测试目标数非判据绿数；`--strict rc=1` 3 字段分列；仍不把它写成「批 2 收口」以外的结论。）

### I.88 K16(M3/M4) 翻执行态 · **提议（只出提议，未翻）** 2026-12-16

**定性**：owner 裁定允许翻执行态，但**排最后一格**；测试期保持**观察模式**；本文件只记提议，**未翻执行态**。

**两个硬前置（缺一不可）**
1. **被拦请求具名可读**：谁 / 哪条规则 / 为什么，落**既有审计链**；用**观察模式 + 全量审计 + `/v1/audit` 同源双态**，**不新造机制**；**不得无声拦**（否则测试分不清「没发生」与「被拦了」）。
2. **可回退**：配置/effect 切，出事**一键退回观察模式**——不是删代码、不是到期自动拆。

**翻之前的判据（先红后绿，先写会红的契约测试）**
- 观察模式下被拦请求 ⇒ 审计链里有具名条目（谁 / 规则 / 原因），与 `/v1/audit` 同源一致；
- 翻执行态 ⇒ 同一请求被拦并具名（不是静默 200/无记录）；
- 切回观察模式 ⇒ 行为回到观察；判据能红（去掉审计条目 ⇒ 红）。

**范围**：只此一件；不与批 2/批 3 合并；不改 `reap_orphan_serve`；不新造面/常驻进程/配置。
**次序**：其余测试/读数/证轨跑完之前**不动这一格**（当前：批 2 自证跑完 100 目标/0 failed；批 3 判据 12 passed）。

**I.88 续（2026-12-16）· 只读核对**：`node tools/p0a_domain_check.js --strict` ⇒ **仍红（`RED 3 处不合规`，rc=1）**，三字段与在案一致：
`SemanticSnapshot.epoch_time` · `SemanticSnapshot.layout_overrides` · `AppState.chat_history`（均"未定，不填日期"）。
表内行 39 · 枚举字段 38。**在案不销，不补日期。**

## 现状与里程碑（2026-12-16 · 收口整理）

**方向（据 `docs/VISION.md`）**：碳硅同构（同一份投影，人与模型看同一格）；判据宪章 Ω/A0/T1；Cellrix = 那扇"看得见的投影面"，动作权在 anaphase 授权之内（只读面 + 管理能力）。WebUI 是同一动作面的**原生 Web 前端**（不模拟 TUI 字符帧），TUI 留给特殊环境与"给 Agent 读"。

**已完成（事实）**：`GET /api/state` 数据面 · 原生前端骨架（时间轴具名 unprojected / 过程行可折叠 / 状态行 / 输入框可编辑）· `POST /api/action`（`ActionRequest` 复用 · manifest 白名单 · 未声明 403 具名 · 已声明 ⇒ agent 收并回执）· 判据 `serve_is_loopback_read_only` 12 passed（两条变异验红）· 孤儿修复（`KillOnDrop`）· 默认并行全量跑完（100 目标行 / 0 failed）。

**里程碑**
- **M1 · 服务面收口**（进行中）：批 3 自报演化已完成；剩：`serve` 判据在**并行全量**中复核一次 + 页面侧读数补一条（输入框可编辑断言已在）。
- **M2 · WebUI 体验对齐（只读侧）**：状态行三灯/计数从 `/api/state` 取；过程行摘要按"最新完成段落首行 + 用时"；动作预览（点 Send 显示将发内容，非静默）。
- **M3 · 动作面闭环**：`send_message` 真发后**回执进时间轴/过程层**（外部读数：会话事件可见）；`SecurityClass::Critical` 只登记契约，新增 Critical 需 owner 另裁。
- **M4 · 对话正文**：等 `SemanticSnapshot.conversation`（S1/S4 冻结；按 `docs/decisions/after-helixmind-lands.md` 触发检查表）。
- **M5 · 在案 ②**：K15/K14 只读定位记录；K16(M3/M4) 提议已出，翻执行态排最后一格（两硬前置）。
**规则**：一个里程碑完成才报下一个；方向问题先查 `docs/VISION.md`，不为可自决项打断 owner；只有 phyt-DNA 要求停才停。

**M1 · 服务面收口 ✅（2026-12-16）**
- 复核：默认并行全量 `cargo test --all-features` = 100 `test result` 行 / 0 failed / 0 FAILED / 无残留（`de1642f` 记录）；
- 页面侧读数：判据断言页面含 `界面（半成品）` / `既有动作桥` / `/api/action`、**不含 `readonly`**（输入框可编辑）、`chat:unprojected`、无 `<iframe>`；`serve_is_loopback_read_only` 12 passed；
- 动作面判据两条 + 变异验红（未声明⇒403 / 已声明⇒agent 回执）。

**M2 · WebUI 体验对齐（只读侧）✅（2026-12-16）**
1. 状态行读 `/api/state`：状态 · 节点数 · 动作数 · 用时（`99882ae`，判据断言 `id=st`）；
2. 过程行摘要 = 节点 label + **最新工具状态与用时**（`f6f7b73`）；
3. 动作预览：点发送先显示将发的 `action_id` / parameters / 白名单来源，回执后显示「已发出 / 未发出 + agent 回执已收到」（`ee19c58`）。
`serve_is_loopback_read_only` 12 passed。

**M3 收口 + anaphase 形状只读核对（2026-12-16）**
- **M3 判为完成**：外部读数 = agent 侧 `ActionResponse`（已声明）与 403 具名（未声明），两条判据 + 变异验红；「回执进时间轴/过程层」**移入 M4**（由 `conversation` 承载，不另造通道）。
- 夹具：默认 `Failure("本夹具走事件流…动作定稿未接线")` 具名保留；成功路径判据用 `MOCK_EMIT=action`。
- **anaphase 只读核对**：`anaphase-helix/src/main.rs:1234` `"send_message"` ⇒ 锁 `act` 后跑 `run_cycle_gated(&message, &gate_cfg)`（最多 `cycle_cap` 轮），**即会写会话事件**（`session_events_path`）⇒ **M4 有现成读端**（会话事件文件），无需新机制。

**M5 · 在案只读核对（2026-12-16）**：`anaphase-helix` HEAD `2e6969b`；`src/session_events/query_tests.rs:584-585` `k15_a_route_groups_periods_by_conversation` 已带 `#[test]`（A-route 判据可跑，非恒忽略）；`k15_target_one_episode_lands_in_one_file` 在本仓 `src/` 下未命中（在别处/待定位）。K16(M3/M4) 提议已出（I.88），翻执行态仍排最后一格。K15 带 ADR-0041 (Proposed) 限定、不当稳定身份锚、不冒充已解；K11/K13 只登记不销。

**M5 · K15 目标判据坐标（2026-12-16）**：`anaphase-helix/tests/session_convergence.rs:450-451`
`#[test] #[ignore = "K15 目标判据：先判据后实现 —— 实现落地后取消 ignore"] fn k15_target_one_episode_lands_in_one_file()`
⇒ 仍在 `#[ignore]`（先判据后实现），**不冒充已解、不取消 ignore**。

## 里程碑状态表（2026-12-16 · HEAD 待 `git rev-parse --short HEAD`）

| # | 里程碑 | 状态 | 凭据 |
|---|---|---|---|
| M1 | 服务面收口 | ✅ | 并行全量 100 目标行 / 0 failed；`serve_is_loopback_read_only` 12 passed |
| M2 | WebUI 体验对齐（只读侧） | ✅ | 状态行 / 过程摘要 / 动作预览（`99882ae` `f6f7b73` `ee19c58`） |
| M3 | 动作面闭环 | ✅ | 403 具名 + 已声明回执，判据 + 变异红（`dcf57fa`）；「回执进时间轴」移入 M4 |
| M4 | 对话正文 | ⛔ 阻塞 | `protocol/src/snapshot.rs` 无 `conversation`（0 命中）；清单 `after-helixmind-lands.md` 已备 |
| M5 | 在案 ② 只读核对 | ✅ | K15 A-route / target 坐标、K14、K16 提议（`149fcb8`） |

**在案不销（不复述细节）**：`--strict rc=1`（3 字段）· 双报告未齐 · 件辛格 2/3/4 · `focus_user_set` 三案 · K15 · `G4-2-lamp-unverified` · B6 · S1/S4 冻结 · K11/K13 只登记不销 · K16 排最后观察模式。
**无剩余可自决项**：M4 等协议字段；K16 与其余 ② 等 owner 裁；其它事项按 VISION 未触发。

## 号名更正（2026-12-16 · 吸收 YB）

**自造里程碑序列 M1–M5 撤回**（上表作废）：`M0–M7` 已被 `helix-mind/docs/helixECO/center/CONVERGENCE-M0-M7.md` 占名，
ECOSYSTEM §3 执行序以该计划为准（M2 先于 M5；M7 UI 条件触发，无主动启动权）。
**改回既有号**：Cellrix **批 2 / 批 3** · **K14 / K15** · **K16** · **phyt-④** · **FlowModus 摘面**。
**FlowModus 摘面**状态 = 「**坐标已确认，摘面待按收敛计划顺序执行**」（`:1` 唯一推理入口 · `:6` 唯一事实来源/anaphase 不持 key · `:117` 调用者身份 · `:279` free_ids · `:291` api_key；F2 ⛔停 / F4 ⛔挂起）；摘面判据 = 全仓 grep `store.api_key` 调用点 = 0 · 不动内核五层 · 不建代理面 · 不 DEPRECATE 整仓。本轮未动实现。

**K16 两硬前置 · 只读核（2026-12-16 · anaphase-helix 2e6969b）**
- ① 具名可读：**观察模式已存在**——`src/adapters/security_gate.rs:66-68` `observe_only: bool`（门**显式声明**）；`:98` 命中观察时返回 `GateVerdict::Observed(format!("{decision}|{effect}|{reason}"))` ⇒ **decision/effect/reason 三件具名**；审计证据在契约**对侧**（`SecurityGateResponse.audit_entry_id`，`:105-106` 注释写明）。观察模式契约测试已存在：`security_gate_observe_tests.rs`（`:216-217`）。
- ② 可回退：`observe_only` 是请求里显式字段 ⇒ 属「配置/effect 切」路径（不删代码）；**具体开关名与 `/v1/audit` 端点未核**（本轮只到上述坐标，不推机理）。
- 本轮未翻执行态、未动实现。

**K16 · ② 补齐核（2026-12-16）**：`observe_only` 在 `anaphase-helix/src/` 下**只**出现在 `adapters/security_gate.rs:66-68/:98`（+ 其观察测试）——**没有** `config.rs` 里的开关、也没有 `src/ci144/server.rs` 的 `/v1/audit` 端点（`v1/audit` 只在 `docs/decisions/ADR-0045`、`ADR-0037` 出现过）⇒ 「可回退开关」与「`/v1/audit` 同源双态」**在本仓当前代码里未核到**，记为缺口，不推机理。**K16 仍未翻执行态。**

**K16 硬前置缺口清单（不翻前必须补齐）**：(a) 可回退开关（配置/effect 项，一键退回观察模式，非删代码）——代码未核到；(b) `/v1/audit` 端点 + 同源双态——`ci144/server.rs` 未核到；(c) 翻前判据先红后绿（观察模式具名条目 = `/v1/audit` 同源 / 翻后同一请求被拦且具名 / 切回观察复位 / 去掉审计条目能红）。三项未齐前**不翻执行态**。
**`--strict` 只读核对（本轮）**：`node tools/p0a_domain_check.js --strict` ⇒ **rc=1**（3 字段在案：`SemanticSnapshot.epoch_time` / `layout_overrides` / `AppState.chat_history`，保持红、不补退休日期）。

## 现状与下一步计划（2026-12-16 · 待审）

**已完成（事实）**
- Cellrix 批 3：`GET /api/state`（结构化）· 原生前端（时间轴具名 unprojected / 过程行摘要 / 状态行读 /api/state / 可编辑输入框 / 动作预览 / 回执→一行过程记录标过程面）· `POST /api/action`（`ActionRequest` 复用 · manifest 白名单 · 未声明 403 具名 · 已声明 ⇒ agent 真回执）· `serve_is_loopback_read_only` 12 passed（两条变异红） · 孤儿修复（`KillOnDrop`） · 默认并行全量 **100 目标行 / 0 failed**。
- 只读定位：K14 坐标（anaphase `src/main.rs:174/:259`）· K15（A-route 有 `#[test]`；target 仍 `#[ignore]`）· FlowModus 摘面坐标（`flowmodus-rs/src/grpc_cmd.rs` :1/:6/:117/:279/:291；**待按收敛计划顺序执行**）· K16 两硬前置核对（① 具名可读已存在；② 可回退开关与 `/v1/audit` 未核到 ⇒ 缺口清单已记）· `--strict` rc=1（3 字段）核对。
- anaphase K14：`DEFAULT_SESSION_EVENTS_LIMIT` 单源（预算按 owner 指示 cap 24→30）；编译 0 error（`87e4fb5`）。

**下一步（按序，一次一件、三步不省）**
1. **K14 判据**：源码级判据（`unwrap_or(50)` 计数 = 0、常量单定义）+ 变异（改回裸 50 ⇒ 红）。放既有测试文件，不新建文件（`main.rs` 行预算余额 27 行）。
2. **K15**：target 仍需实现（先判据后实现）；不擅自开工实现、不销在案红；A-route 侧已可跑。
3. **K16**：补两硬前置缺口（可回退开关、`/v1/audit` 同源双态 + 先红后绿判据）；**排最后**，测试期观察模式。
4. **FlowModus 摘面**：待收敛计划顺序；判据 = 全仓 grep `store.api_key` 调用点 = 0。
5. **对话正文（WebUI）**：条件触发 = `SemanticSnapshot.conversation` 出现（当前 0 命中，S1/S4 冻结；清单 `after-helixmind-lands.md` 已备，现在不要做）。
6. **在案红**：`--strict rc=1`（3 字段，不补退休日期）· 双报告未齐 · 件辛格 2/3/4 · `focus_user_set` 三案 · K15 · `G4-2-lamp-unverified` · B6 · K11/K13 只登记不销 · S1/S4 冻结。

**号名**：不新造里程碑号；沿用现有项名（批 2/批 3 · K14/K15 · K16 · phyt-④ · FlowModus 摘面）。

**K16 前置 · 更正（2026-12-16 · 吸收 YB + 现场直核）**：两硬前置在 **Tuck（`rs` 分支）**，不在 anaphase。直核命中：
`crates/tuck-core/src/config.rs:188`（`/v1/audit` 空时答 `no_audit_chain`）· `:236` · `crates/tuck/src/main.rs:295` · `crates/tuck-gateway/src/access.rs`（`AccessConfig{default_action:Deny, observe_only}`）。
⇒ 我之前「审计链/开关不存在、必须新造机制」是**借错轴**（在 anaphase 仓查 Tuck 的东西）；K16 应**按 Tuck 现场复核**：观察态是天然形状（`access_observe_only` 默认 true）、`/v1/audit` 已存在、`tests/security_gate_test.rs` 是 K16 第一道回归网。
**CI-144（本地 CommonIntents）** 提及时不可忘。**K16 仍未翻执行态**（排最后、观察模式）。

**K16 复核 · Tuck 现场读数（2026-12-16，Tuck `rs`）**
- `default_audit_path(enabled, configured, home)`（`crates/tuck-core/src/config.rs:153-158`）：`!enabled || !configured.is_empty()` ⇒ None；否则 `{home}/audit.chain`。
- `access_observe_only: bool`（`config.rs:396`，`#[serde(default = "default_true")]` 由 YB 坐标给出，本轮核到字段行）。
- `--init` 骨架（`crates/tuck/src/main.rs:360-366`）只写 `[server]` 与 `[gateway]` 的 `enabled/api_key/audit_anchor_every/audit_anchor_key/upstream` ⇒ **不写** `access_rules_path` / `access_observe_only` / `audit_path`。
- 仓内无真实配置（`.gitignore` 忽略 `config.toml`/`*.jsonl`）；真实值在 `~/.helix/tuck/config.toml`（`TUCK_HOME` 可改）或 env；env 覆盖只 `TUCK_GATEWAY__ENABLED/__UPSTREAM/__AUDIT_PATH`（config.rs:245/250/255）⇒ `access_rules_path` 与 `access_observe_only` **无 env 通道**。
- **结论收窄**：骨架下 `/v1/audit` 有链（不触发 `no_audit_chain`）；「被拦请求具名可读」← 待 `access_rules_path` 装表（= gate=none 时无规则可读）。**K16 仍未翻、排最后、观察模式。**

**FlowModus 摘面 · 只读盘点（2026-12-16 · FlowModus 6986dc5）**
- 全仓 grep `store.api_key`（不含 target）= **1 处**，且是测试：`flowmodus-rs/src/registry.rs:387`（`assert_eq!(store.api_key(Tier::Paid, "deepseek")…`）。
- 生产路径的 api_key 取值：`flowmodus-rs/src/grpc_cmd.rs:291` `.api_key(tier, &c.supplier_id)`（非 `store.api_key` 字面）。
- ⇒ 摘面判据「`store.api_key` 调用点 = 0」当前**未满足**（1 处测试）；且需先定生产取值点（`:291`）算不算“调用点”。本轮只读盘点，未改实现。

**FlowModus 摘面 · 口径消歧（2026-12-16，吸收 YB + 现场直核）**
- `grpc_cmd.rs:289-291` 就是 `self.store.api_key(tier, &c.supplier_id)`（跨三行，字面 grep 才漏）⇒ 「手」的坐标齐，**无待定口径**；
- `registry.rs:387` 属单测 `api_key_roundtrip_and_never_in_declaration`（`:379`），测的是 `RegistryStore::api_key`（`:216`）读密钥 = **感知侧**，不是转发面；
- `docs/decisions/ADR-0105-interoception-not-debt.md`（Accepted，2026-10-09 人类定位更正）：FlowModus 是内感受器/生存账本，**不是待清理负债**；摘「手」不摘「感知」；被摘的是 **grpc 转发面 + 转发面上的 `store.api_key` 归零**（不是全仓字面 grep = 0）；内核五层应强化。
- ⇒ 判据「全仓 `store.api_key` 调用点 = 0」**改写为「转发面（`grpc_cmd.rs` 路径）上的 api_key 取值归零」**；感知侧（registry/单测）保留。

**K16 硬前置 ① 已有判据覆盖（2026-12-16 · Tuck rs 只读核）**：`crates/tuck-gateway/tests/security_gate_test.rs:77 installed_gate_names_its_verdict_even_in_observe_mode` · `:152 every_verdict_leaves_a_row_in_the_audit_chain` ⇒ 观察模式具名 + 每次判定审计链留行已由测试覆盖；② 可回退 = `access_observe_only`（配置切，无 env 通道）。**K16 仍未翻（排最后、观察模式）**。
**FlowModus 摘「手」**：`f61c514`（`cmd_grpc` 具名退场 + `FLOWMODUS_GRPC_LEGACY=1` 可回退）· 判据 `the_forwarding_face_does_not_read_supplier_keys` 1 passed · 变异（退场前加 `.api_key(`）FAILED 已回滚。
**运行契约（吸收 YB，长期有效）**：默认动作 = 继续；每格收口（commit + 实跑读数）后按既有执行序自动起下一件；只在四类真阻塞停（触发未到 / 人类签署硬前提 / 缺外部读数权限 / 判据红且修法改形态或行为），停时写：阻塞类型 + 解除条件 + 并行只读旁路。

**K16 前置 · 收尾（2026-12-16）**：`cargo test -p tuck-gateway --all-features --test security_gate_test` ⇒ **4 passed**；默认特性 `E0433 tuck_audit` = feature 门（`tuck-gateway/Cargo.toml:10 default=[] · :20 audit=["dep:tuck-audit"]` optional；同族陷阱见 `ADR-0006:119`）⇒ K16 读数须带 `--all-features` 复核。装表分支：`tuck/src/main.rs:259-270`（空⇒None；非空⇒读 JSON + `AccessConfig{observe_only, ..Default::default()}` + `AccessTable::compile`）；`lib.rs:217-228` reason 两条具名分支；`lib.rs:199-203` 是否拦由 `observe_only` 决定。⇒ **K16 硬前置 ① 判据实跑 4 passed、② 配置开关具备；未翻执行态（排最后、观察模式）**。

**`--strict` 三字段 · 退休条件只读留档（2026-12-16）**：`docs/hash-domain.md:31-33` 逐字段写明（`epoch_time` / `layout_overrides` 等实现 `ViewHashCompute` 或改线格式时一并裁决；`chat_history` 等跨会话需求或 `turn/*` 事件族出现时改事件流派生），三行均标「未定（不填日期）」；配套坐标 `docs/dom-contract.md` + `tools/p0a_domain_check.js`。⇒ 只读留档完成，**保持红、不补退休日期**。
**K15 归类修正**：target 判据已是会红的 `#[ignore]`（`tests/session_convergence.rs:450-451`，注释「实现落地后取消 ignore」）· A-route 判据带 `#[test]` 可跑（`query_tests.rs:584-585`）· 正解见 `ADR-0048:5117`（session_id 容器锚 / job_id 内容锚分离；L0 临时缓解待 L1 退役）⇒ 归为**自决项**（非「缺外部权限」），带 ADR-0041 (Proposed) 限定、不当稳定身份锚；**不擅动实现**。

## 计划（2026-12-16 · 行而后知）

**目标（可交付结果）**：让 WebUI 从「只读投影 + 动作桥」推进到「**有对话正文且正文是投影事实**」——唯一要件 = `SemanticSnapshot.conversation` 进入协议。
**步骤**（按 `docs/decisions/after-helixmind-lands.md` 检查表，一次一件）：
1. `protocol/src/snapshot.rs`：加 `conversation: Option<Vec<ChatEntry>>` + `#[serde(default)]`，构造函数补 `conversation: None`（0.1/0.2）。
2. `ui/src/presentation.rs::conversation_from_projection()` 接 `snap.conversation`；其余四个 `*_from_projection()` 只接协议里有的字段（thinking 不进协议 ⇒ 保持返回无）。
3. 判据翻面：`s1_removal_loses_no_conversation`（`--ignored`）红→绿；`chat_reaches_the_browser_face` C1/C3 同；`chat_geometry_agrees_in_the_fixture` 解除 ignore。
4. `serve.rs`：`/api/state` 的 `messages.unprojected` 自动转 false（三态按投影判定），页面时间轴开始渲染消息。
**约束**：S1/S4 仍冻结；本轮只落协议字段 + 投影接入 + 判据，不加新机制、不改 ADR、不冻接口；`anaphase ci144` vendored 副本同步与 `@ rev` pin 属落地时谁加字段谁负责（0.3）。

**更正（同轮自查）**：上一段是**触发后的预备计划**，**现在不实施**——S1/S4 仍冻结，`after-helixmind-lands.md:4`「现在不要做（字段还没有）」；触发条件 = `SemanticSnapshot` 出现 `conversation` 字段。在触发前不动 `protocol/src/snapshot.rs`、不解除任何 `#[ignore]`、不改判据。**本轮无实现代码改动。**

**只读核对 · `chat_geometry_agrees_in_the_fixture` 的 ignore 原因（2026-12-16）**
- 判据 (`cli/tests/chat_geometry_agrees_in_the_fixture.rs:47`) 的 ignore 理由称「几何由部件级判据覆盖（`ui/tests/assembly_cost_reading.rs`、`ui/tests/history_text_is_drawn_once.rs`）」。
- **实跑**（`cargo test -p cellrix-ui --test assembly_cost_reading --test history_text_is_drawn_once`）：
  `assembly_cost_reading` → **0 passed / 0 failed / 1 ignored**（其唯一测试 `per_frame_cost_at_several_history_sizes` 是 reading 非判据，`#[ignore]`，`assembly_cost_reading.rs:29`）；
  `history_text_is_drawn_once` → **2 passed / 0 failed**。
- ⇒ 覆盖说法**一半为虚**：`assembly_cost_reading` 不是判据（自述「reading, not a gate」）⇒ 几何覆盖实际只由 `history_text_is_drawn_once` 的 2 条扛着；ignore 理由里把它列为「几何覆盖」是**名实不符**。**不动在案红、不改 ignore 文本**，仅留档；建议（下轮）把 ignore 理由改为只引 `history_text_is_drawn_once`，并核该 2 条是否真覆盖几何断点。

**只读续核（2026-12-16）**：`ui/tests/history_text_is_drawn_once.rs` 两条断言分别是 `the_answer_text_appears_once_on_screen`（`n == 1` 正文只画一次）与 `the_think_row_carries_reasoning_and_not_the_answer`（Think 行含推理不含答案）——**都是内容/计数判据，不含几何断点**（折行、行数、参考几何）。
⇒ **几何部件级覆盖欠账（登记，不销红、不改 ignore 文本）**：`chat_geometry_agrees_in_the_fixture` 的 ignore 理由所引的两个文件，一个非判据、一个不含几何；App 级几何目前**无判据可跑**。解除条件 = 对话成为协议事实后该判据解除 ignore（`after-helixmind-lands.md` 触发），或另立部件级几何判据（需新增判据，属下一格可自决项）。
