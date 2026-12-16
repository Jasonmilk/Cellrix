# 提议：CI-144 协议加 `conversation` 字段（**只提议，未实现**）

> **2026-12-16 更新**：owner 已确认写方 A；已按 bounded 版本落地字段
> `ConversationView { entries, as_of_seq, has_more }` + `ChatEntry { seq, role, text }`
> （取代本提案第 1 节的 `Option<Vec<ChatEntry>>`）。见 `protocol/src/snapshot.rs`。
> `conversation_from_projection()` 已接字段；S1 的拆除与 2.x 的判据仍待办。

> 层：②（需 owner 签）。Cellrix 只提议，不实现、不改 `PROTOCOL_VERSION`、不碰 anaphase 投影源。
> 依据：2026-12-13 实测——`protocol/src/snapshot.rs` 里 `chat`/`thinking`/`response` 零命中；
> TUI 的五条后门已封（`[chat:unprojected]` 等具名），对话所以暂时上不了屏。

## 1. 字段与形状（最小）

在 `SemanticSnapshot` 上加一个顶层可选字段：

```rust
/// 每个会话边界内的对话条目。**只读投影**：谁写由记忆层决定，Cellrix 不写。
#[serde(default, skip_serializing_if = "Option::is_none")]
conversation: Option<Vec<ChatEntry>>,

pub struct ChatEntry {
    pub seq: u64,          // 单调序号：两面逐条对齐的锚（**不用时间戳**，避免时钟进投影）
    pub role: Role,        // Driver | Helix | System（未知值安全降级）
    pub text: String,      // 正文（可能为空 = 诚实零长度答复）
}
```

- **不放 `SemanticNode`**：那是面板/控件，一条对话不是面板。
- `Option` + `#[serde(default)]` ⇒ 缺字段的老上游不报错，Cellrix 走"未投影"三态。
- **红线**：`conversation` 只能由**记忆层**写；身体（anaphase）不得把记忆内容塞进快照。

## 2. 版本策略

- 只增不改 + `#[serde(default)]` ⇒ **不必升 `SAP_VERSION`**（那是二进制分帧用，`protocol/src/sap.rs:18`）。
- 但 anaphase 侧有 **vendored 协议副本**（`anaphase-helix/src/ci144/mod.rs:3-20`，注释 `@ 21d13d4`）⇒
  加字段必须同时改那份副本并升 pin 注释，否则"注释说旧形状，代码是新形状"。
- 需要一条**形状互读**判据：老快照 → 新代码（`conversation=None` 不 panic）；新快照 → 老消费者（忽略字段）。

## 3. 两面一致性（Cellrix 侧怎么验）

- `ui/src/presentation.rs` 的 `conversation_from_projection()` 是**唯一入口**（已存在，今天恒返回空）。
  加字段时**只改这一处**：把 `snap.conversation` 映射成 `&[ChatEntry]`。
- 判据沿用现有三条，全部自动点亮：
  1. 屏上 `[msg:N]` 集合 == 面里 `[msg:N]` 集合（`cli/tests/chat_reaches_the_browser_face.rs::C1`）；
  2. 0 条 ⇒ `empty=1`；连接被拒 ⇒ 拒绝（同上 `C3`）；
  3. 缺字段（老上游）⇒ 显示 `[chat:unprojected]`，不空白、不编造（`isomorphism_no_fact_reads_in_the_paint_layer` 已守）。
- `seq` 单调一致：两面按 `seq` 排序后逐条相同；不满足 ⇒ 红。

## 4. 谁写（前提，不是实现细节）——**且不约束 Helix-Mind 的内部形状**

- 按 owner 定位：对话是**记忆**，写方只能是记忆层（经 CI-144 到快照）。
- **Cellrix 不要求 Helix-Mind 保留任何现有结构**（它即将大改）：本提议只定义**协议这一层的字段与语义**，
  记忆层内部怎么组织、有没有会话实体、谁来写，全部由 Helix-Mind 侧自行决定。
- anaphase 今天**在写**记忆内容（`UserMessage` / `Attempt` / `AssistantReply`，
  `anaphase-helix/src/session_events/types_and_stream.rs:16-52`）——红线，需处置（删/停写/只留元数据）；
  处置方式由 owner 定，**Cellrix 不依赖其形状**。
- **加字段的连带改动（实测）**：`SemanticSnapshot` 有个构造函数在 `protocol/src/snapshot.rs:99`
  （`Self { epoch_time, status, … }`），加字段必须同时给它一个初值（`conversation: None`），
  否则整仓编译不过（我用变异验证过：只加字段 ⇒ `E0063 missing field`）。
  同理 anaphase 的 vendored 副本也要同步（并升 `@ <rev>` pin）。

## 5. Cellrix 侧的接入代价（估算）

- 改 1 个函数（`conversation_from_projection`）+ 1 个字段映射；判据**不需要新增**（3 条已在等）。
- 删除 S1（临时桥）与 `[chat:unprojected]` 标记：1 次提交 + 1 条判据改写。
