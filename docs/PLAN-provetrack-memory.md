# 证轨 × 记忆检索：方向与计划（2026-12-20）

状态：**先确认、先计划；尚未开工**。旧残留记忆已于本轮清除。

## 0. 结论先说

- **方向成立**：DSH 的 trajectory 是一个视图形状（消息/时间/tool/prompt 等），
  但 Cellrix 要的是 **证轨 ProveTrack**：不止“发生过什么”，还要回答
  “为什么信它、依据哪条证据、判据怎么过/怎么不过、账记在哪、从哪一轮续来的”。
- **但现状还没达到**。当前证轨里“记忆检索”只有数量与 top-3 id，**Mind 实际返回的
  edges 在适配器里被丢掉了**，所以“搜到什么、连了哪些片段”现在还看不到。
- 下一步不是再做 UI 装饰，而是先补 **retrieval 的事实载体**，再谈展示。

## 1. 已确认的事实（代码/数据）

1. Helix-Mind `QueryResponse` / `HelixQueryResult` 已经提供：
   - `nodes`（id, content_json, node_type/层, phase_state, concentration, activation/heat, created_at …）
   - **`edges`**（source_id, target_id, weight, relation_type, is_soft）
   - `trace_id`, `latency_ms`, `is_partial`, `exhaustion_reason`, `effective_mode`, `mode_negotiation`,
     `activation_vector`, `impasse_level`, `suggested_actions`。
2. `anaphase-helix/src/adapters/mind.rs` 的 `QueryResult` 目前只保留
   `nodes / impasse_level / suggested_actions / provenance`；**`edges` 没有解析**，trace/latency 等也没带出。
3. 现在 `context/inject` 事件通常只有：
   `chars / injected_chars / nodes(个 number) / choice{tiers,top3} / resume_from`（有部分还缺）。
   `top3` 只有 id/tier/activation/phase；**没有完整检索集合，也没有边**。
4. `memory_retrieval` 里已有 `assembled`（stable prefix/volatile tail/budget/nodes kept/dropped/
   stripped_ids）但还没有成为可查询的证轨事实。
5. 当前 ProveTrack 已有：用户消息、attempt、tool/call/result、verdict、ledger、turn end 等；
   缺的是 **memory retrieval + edges + selection/assembly** 这一层。

## 2. 我们说的“更完善”到底多什么

DSH trajectory 的中心是“会话/请求轨迹”（消息、tool、prompt/timing 等）。
Cellrix 证轨要沿同一根事件流再长出证明层：

1. 人问了什么；
2. Mind 检索了什么（query、trace_id、命中节点、边、activation、是否 partial）；
3. 哪些节点被选中/注入（kept/dropped、预算、顺序）；
4. 模型据此说了什么、调了什么工具；
5. 工具证据是什么；
6. 哪些判据通过/不通过，最终 verdict / ledger / 失败原因；
7. 这段从哪一轮的 lineage 续来（resume_from）。

“更完善”是**目标**，不是当前自我认证。

## 3. 计划（按依赖顺序）

### P0 契约：MemoryRetrieval 事实形状
定义一份不可猜的 retrieval 记录（周期内）：

- query / trace_id / latency_ms / is_partial / exhaustion_reason / impasse_level；
- requested_mode vs effective_mode + negotiation；
- nodes：**所有返回节点**（不是 top3）的 id、tier、activation、phase、concentration、是否 recessive；
   为体积可存摘要/前 N 字；注入中实际用到的节点另标 used/kept；
- edges：source、target、relation、weight、is_soft；
- assembly：nodes_total/kept/dropped、budget、used、stripped_ids；
- **缺字段必须具名**（`edges: absent`，不是 0）。

### P1 采集：把 Mind 已给的都带上
- 扩展 `QueryResult` 接住 edges + trace/latency 等；
- 在 `memory_retrieval`/`context/inject` 的证轨路径写入上述记录（会话事件，不只内存）。
- 禁止改 Mind 事实来源：只是消费已有 QueryResponse，不在 Anaphase 再算一份事实。

### P2 显示：证轨里增加“记忆”段
- 每轮展一个 `记忆检索` 段：
  - 搜索 query、hit 数量、是否 partial；
  - 命中节点列表（按 activation，tier/phase/used 标签）；
  - **连接图**：`A --[Semantic 0.82]--> B`，可点击对应节点；soft edge 具名；
  - 点开节点看正文/摘要、id、tier、activation、是否注入；
  - `kept/dropped/stripped` 和预算读数。
- 语义：先给结果摘要，再展开；不把原始 JSON 铺开。
- 和现有 ProveTrack（attempt/tool/evidence/verdict）同一时间线，不另开第二份事实。

### P3 判据
- Mind stub 返回 N nodes + M edges ⇒ 证轨读出同样的 id / edge 集合（不能丢边）；
- top3 之外的第 4 个节点也可见；
- `edges` 缺失时显示 `edges: absent`，不能显示 0；
- 注入 kept/dropped 与 assembly 读数一致；
- 实际周期（非 stub）能展开看到“搜到 77 / 1219 或其它节点及边”；
- 页面默认折叠、按需展开，不因渲染重建。

### P4 之后
- 再把当前仅 base 的 TUI `ProveTrack` / WebUI 的证轨段接上同一数据。
- 这一步完成后再谈“复刻 DSH trajectory 的交互”，不抢先后。

## 4. 不做 / 边界

- 不把 DSH 的 trajectory 或 Markdown UI 原样拷来；
- 不伪造图谱、不补不存在的边；没有 = absent；
- 不在 UI 层重算检索；
- 记忆内容可能进入事件流，必须能由用户清除（否则重演 77/1219 的残留）；
- 本轮只到这个计划和清理，不开始实现。

## 5. 进展（2026-12-20 11:35）

- P1 已做：`QueryResult` 新增 `edges: Option<Vec<MemoryEdge>>`、`trace_id`、`latency_ms`、`is_partial`、`exhaustion_reason`；
  `GrpcMindAdapter` 从 `HelixQueryResult.edges` 等接线；`AgentContext` 记住本次检索。
- 证轨事实：`context/inject.data.memory_retrieval` 现有 query / trace_id / latency_ms / is_partial /
  exhaustion_reason / nodes（完整返回节点，含 content、tier、activation、phase、concentration）/ edges /
  edges_absent / nodes_returned / assembly 摘要 / injected_chars。全部节点保留，不截 top3；
  `edges` 缺失具名 `edges_absent:true`（不是 0 条）。
- P2 已做（WebUI）：左栏每个 turn 新增「证轨」按钮 → `/api/trace?period=`（代理 `/v1/events`）→ 右侧抽屉：
  query、trace、命中节点（可展开正文）、`source —relation weight→ target` 连接、assembly 计数、原始 JSON。
- 判据：`tests/mind_integration.rs` 的 gRPC mock 断言 edges/trace 到达 QueryResult；`run_cycle/tests.rs`
  断言 retrieval detail 含 2 个节点、边、trace 元数据、edges_absent 语义。anaphase lib 343 pass；
  Cellrix CLI 7 pass；line budget pass。WebUI 页面 JS node --check pass；旧 period 无 retrieval 显示取名；
  CDP 注入 sample 验证节点/edge 渲染和截图。
- 仍需：per-node kept/dropped（AssembleDropped 目前未从 Mind 传；只到 counts）；新版本的用户栈重启后才有
  新事件；旧会话没有 memory_retrieval（显示 "没有" 而不是伪造）。

### 记录路径 / GitHub
- 唯一事实写入现有 session stream（路径由 `session_events_path` 配置，当前 `~/.helix/anaphase-sessions`）。
- 未新增任何被 git track 的记录文件；三个仓库 `data/` 都在 `.gitignore`；tracked 的只有 fixtures。

## 6. 修复：证轨抽屉“没信息”（2026-12-20 11:46）

- 事实：`memory_retrieval` 在 `context/inject.data.choice.memory_retrieval`（因为 memory_choice_detail 被放进 choice），
  WebUI 之前找 `data.memory_retrieval` → 什么都看不到。数据在：最新轮 6 nodes / 15 edges / query / trace。
- 修：同时读 `data.memory_retrieval || data.choice.memory_retrieval`；用最新真实轮验证：
  query「我具体什么时间告诉你我喜欢橙子的?」、6 节点、15 Temporal 边显示；node --check pass、CLI 7 pass。
- 需要重启/刷新 `cellrix-cli serve`（50050）才能加载新页面；anaphase 50061 不用重启。
