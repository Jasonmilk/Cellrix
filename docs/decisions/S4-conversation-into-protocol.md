# S4 一页纸：把"对话"变成协议事实（**未实现**，供裁决）

> 用途：在点亮 S1（临时桥）之前，先把"若走 S4，要动哪些地方、各动多少"摆出来。
> 本文只陈述代价，不实现、不改协议、不改 anaphase。

## 0. 今天的事实（已量）

| 事实 | 位置 |
|---|---|
| 对话只活在 TUI 进程内 | `ui/src/app/state.rs:99` `chat_history: Vec<ChatEntry>` |
| 浏览器读的投影不含对话 | `ui/src/grid.rs:21` `rows(&SemanticSnapshot)`；`SemanticSnapshot` 字段：`epoch_time / status / metrics / semantic_tree / active_focus / layout_overrides / pfp`（`protocol/src/snapshot.rs:7`） |
| `serve` 自己构造快照，与 TUI 不同进程 | `cli/src/serve.rs:30` |
| anaphase 侧**有一份 vendored 协议类型** | `anaphase-helix/src/ci144/mod.rs:3-20`（注释写 "Vendored protocol types (Cellrix cellrix-protocol @ 21d13d4)"） |
| 投影生成点 | `anaphase-helix/src/ci144/mod.rs:239` `project_snapshot(&AgentSnapshot, clock_secs)`；调用者：`mod.rs:398`（`projection_now`）、`main.rs:1203/1205` |
| 版本常量（名字要先对齐） | `protocol/src/sap.rs:18` `SAP_VERSION: u8 = 0b0001`（二进制分帧用）；协议侧另以**vendored rev 注释**（`@ 21d13d4`）当版本锚 |

## 1. 协议字段（改哪里、加什么）

- 结构选择：**不放 `SemanticNode`**（它是"面板/控件"，一条对话不是面板）；新增顶层字段
  `conversation: Vec<ChatEntry>`（或 `Option<...>`，`None` = 老快照/不提供）。
- `ChatEntry`：`role`（enum，未知安全降级）、`text`、`seq`（单调序号，供两面逐条对齐；不用时间戳，避免时钟进投影）。
- 两面兼容：`#[serde(default)]` ⇒ 老快照缺字段时为空，不报错。
- **代价**：`cellrix-protocol` 与 anaphase 的 vendored 副本**必须同时改**，且要更新 `@ <rev>` 注释所指的 pin。

## 2. 投影源：**不是编排层**（2026-12-13 实测修订）

**定位（owner 明确）**：anaphase 是**身体**（行动日志/执行状态/错误/会话元数据），**不是记忆**；
对话是记忆，归 helix-mind 的记忆层。⇒ S4 的 `conversation` 投影源**不应**是 anaphase 的 `chat_history`。

> ⚠️ **2026-12-13 更新（owner）**：Helix-Mind 即将**大改**。下表关于 Helix-Mind 的实测
> **只作当时的事实记录，不构成任何约束**——不要对齐它现在的形状（无 L3 会话实体之类）。
> Cellrix 只依赖 **CI-144 协议一层**：`SemanticSnapshot` 里有没有 `conversation` 字段。
> 下表的"身体侧"一条仍然成立（红线），"记忆层"一条仅存档。

**两条实测（当时记录，不构成约束）**

| 问题 | 实测 | 位置 |
|---|---|---|
| 记忆层今天有「对话」实体吗？ | **没有会话边界**：有 `NodeType::L3` 与 `Node`，但 `session_id`/`conversation_id` 在 core/api/storage **零命中**；也没有"对话正文写入 L3"的路径（写 L3 的全是 sunset/digest/hibernate 这些归档方） | `helix-mind/crates/helix-mind-core/src/graph.rs:11`（`enum NodeType`）`:163`（`struct Node`）；`storage/src/engine.rs:411`（只有 `get_nodes_by_type`） |
| 身体今天保留对话正文吗？ | **保留了**（与"身体≠记忆"冲突）：会话事件流里有**消息级**事件 `UserMessage`（人的原话，写入时脱敏）、`Attempt`（模型输出，脱敏）、`AssistantReply`（该周期最终答复） | `anaphase-helix/src/session_events/types_and_stream.rs:16-52` |

⇒ **身体已经在临时保管对话**。所以 S4 有两条路，**代价与合法性不同**：

- **S4a（快、但不合法）**：协议加字段，投影源 = anaphase 会话事件里的消息级事件。
  代价小（改 `project_snapshot()` 一处 + `projection_now()` 同步），但**把记忆职责留在身体里**，
  与定位冲突 ⇒ 必须写成"临时保管 + 迁移条件"，与 S1 同样是桥，只是桥搬到协议层。
- **S4b（正途、要跨两仓）**：记忆层先长出「对话」实体（L3 + 会话边界字段 + 写入路径 + 按会话聚合接口），
  S4 的投影源改为记忆层；anaphase 只保留行动日志。
  代价：helix-mind 侧新增实体与写入方 + Cellrix 侧协议字段 + 兼容判据；**且要先答"谁写记忆"**（今天没有写入方）。

**投影点的具体改动（两条路都要改这两处）**
- `anaphase-helix/src/ci144/mod.rs:239 project_snapshot()`：新增 `conversation` 映射；
- 同文件 `:398 projection_now()` 同步（否则面板与信封再次漂移——`:245` 的注释说明这坑踩过一次）；
- 调用者 `anaphase-helix/src/main.rs:1203/1205`；
- 行预算：anaphase 有"行预算 FAIL 清单 ⊆ 已登记"的门，新增字段要过这道预算。

## 3. 版本协商（升不升、怎么兼容）

- 若 `conversation` 用 `#[serde(default)]` 且**只增不改**：老消费者忽略新字段即可 ⇒ 可不升 `SAP_VERSION`（SAP 是二进制分帧，字段无关）。
- 但 anaphase 的 vendored pin **必须升**（否则"注释说 @旧rev，代码是新形状"）。
- 需要一条判据：新旧形状互读（老快照 → 新代码不 panic；新快照 → 老消费者忽略字段），**否则"兼容"只是声明**。

## 4. 两面一致性（怎么保证同源）

- S4 之后：TUI 网格与 `/state` 都读 `SemanticSnapshot.conversation`，`chat_history` 降级为"本地未上行的输入缓冲"。
- 判据沿用 S1 的 C1（屏上 `[msg:N]` 集合 == 面里集合），但**事实源**从 `chat_history` 换成快照字段 ⇒ 同一条判据跨两个阶段都成立（这是 S4 的真正好处）。
- 需要补：`seq` 单调且两面一致；缺字段（老上游）⇒ 面报 `empty=1` 而不是空正文（与 S1 的 C3 同口径）。

## 5. 三条路线的代价对比（同一把尺）

| | 改动面 | 门 | 判据缺口 | 终态性 |
|---|---|---|---|---|
| S1 临时桥 | `cli/src` 一个面 + 复用 `serve` 测试写法 | 新增 1 扇 loopback 面（**待人类确认豁免**） | 3 条（已落地，红） | ❌ 桥 |
| S3 IPC 桥 | `run` 里一段 IPC + `serve` 侧客户端 | 新增 IPC 面（比 TCP 弱） | 3 + 2 条（契约/断连） | 半 |
| S4a 进协议（投影自身体） | 协议字段 + `project_snapshot()` + vendored pin | 动两道禁改；且**违反"身体≠记忆"** | 3 + 2~3 条 | 半（协议层桥） |
| S4b 进协议（投影自记忆层） | 记忆层实体+写入方 + 协议字段 + 投影 + pin | 动两道禁改 + 跨两仓 | 3 + 4~5 条（会话实体、谁写、兼容、seq、缺字段） | ✅ |

## 6. 需要人类裁的两件事

1. **S1 的 loopback 面是否算"开面"**：本面只在本机、只读、不新增对外路由、不改变"Cellrix 对外 HTTP 面 = 0"的语义；
   但边界写着"新增监听面须 owner 签"。**未签之前不点亮。**
2. **顺序**：`先 S1 后 S4`（先看见界面，S4 等第二个消费者出现）还是 `直接 S4`（一次到位，但跨两仓 + 两道禁改门）。
3. **S4 走 a 还是 b**：S4a 快但把记忆留在身体里（与定位冲突）；S4b 正途但要先答"谁写记忆"。
   ⚠️ 今天的实测是：**身体已经在临时保管对话**（消息级事件），所以"走 a"不是零成本——它把冲突固化。
