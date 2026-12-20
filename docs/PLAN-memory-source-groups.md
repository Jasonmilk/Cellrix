# 记忆片段按来源经历根分组 + 时间戳（2026-12-20）

## 理解

用户要的不是“检索排名一条条平铺”，而是**按记忆的来源经历来读**：

- 先显示来源经历的**根/经历标题**（根可能没被这次检索命中，只作为分组标题，不是伪造的“被引用节点”）；
- 下面挂这次真正命中的记忆片段；
- 每个片段显示时间戳（MemoryNode.when）；
- 保留原来的 hover→看清片段、click→证轨定位到该片段；工具 chip 也是同一套交互。

## 数据来源（不改事实）

- MemoryNode.content 自带 `Session: <period_id>`；取**最后**一个匹配（正文里可能带别处引用）。
- `/api/session-index?limit=1000`（Anaphase `/v1/sessions?limit=` 的只读代理）给
  `period_id → conversation_id（根）` 与根 period 的 preview/name；根标题取根行。
- 找不到根时明确写「来源经历已不在当前列表（<短 id>…）」；完全不具名写「来源未标注」。不伪造根名。
- 时间戳取 `MemoryNode.when`（created_at，RFC3339），按浏览器本地时区格式化为 `YYYY-MM-DD HH:mm`。

## 展示

- 过程块内：`来源经历 · <根标题> · N 片` 分组；每片一行 `时间 + chip`，按组内时间降序、组间按最新时间降序。
- 证轨抽屉：记忆命中同样按来源根分组；节点 summary 带时间，便于点开核对原文；仍保留 edges。
- hover：chip 浮层包含时间、来源根、完整片段（截 1200 字）；click：`showTrace(period, nodeId)` 聚焦节点。
- tool chip 的 data-focus=`tool#i`，memory chip 的 data-focus=`<node id>`，两者都走相同的 showTrace 聚焦逻辑。
- 根标题不是 chip；不是本次检索证据，避免假装它被检索到。

## 验证 / 边界

- 当前 store 19 个 periods、6 个 conversation root；分组后显示根 preview（如「我回来了,记得我吗?哈哈」），
  片段带 2026-12-20 13:37 等时间。测试期间污染 Mind 的临时 Session 无索引，显示「来源已不在当前列表」。
- 历史超过 limit=1000 的 period 会落入上述 fallback；不会错挂根。

## 再修订：区分「本经历」与「本经历外」

- 用户要求：记忆追溯必须先分本经历 / 本经历外，否则来源根交叉会混淆。
- 当前经历根来源：
  - `enrichLatestProcess` 用 latest-trace 的 period_id 经 session-index 映射到 conversation root，并写入 `currentRoot`；
  - 选中某轮 `selectTurn(root,period)` 时 `currentRoot=root`；新会话清空，发送后重新由 latest-trace 解析。
  - 新 period 尚未进 session index 时，enrich 会刷新一次索引（否则当前经历根为空）。
- 过程块/证轨的记忆小节按顺序：**本经历 → 本经历外 → 来源未知**（无 currentRoot 时只展示来源经历组）。
  找不到根的组归「来源未知」，不冒充本经历外。
- 过程摘要：`记忆 N（本经历 a / 本经历外 b / 来源未知 c）`（c=0 不显示）。
- 实测：两轮同一经历 SCOPE3→SCOPE4：currentRoot 正确；第二轮出现 `mscope local`（本经历 1）与 external/unknown；
  摘要 `记忆 22（本经历 1 / 本经历外 21）`。

## 证轨可读性 + 关键词（2026-12-20 14:10）

- 证轨抽屉顶部固定显示：原始问题、**检索关键词**（`queryTokens` 复刻 Mind 默认 stopwords tokenizer：去标点/去停用词/按 Han run 切分）、trace/延迟/partial/returned。
- 实测「我最喜欢的数字是多少?」：关键词 = 我最喜欢 / 数字 / 多少（与 Mind 默认分词一致）。
- 可读性：思考、工具、记忆、连接、组装、原始 JSON 各为 `<details class="tsec">`，默认收起；
  记忆节点组也为折叠 `<details class="mgroup">`；默认首屏只有关键词摘要 + 6 个节标题，不再一次铺 24 节点/73 边。
- `showTrace(period, focus)` 进入时会把目标节点的所有 `<details>` 祖先打开，再滚动并 highlight，
  所以从过程 chip 点击仍能直接看到目标节点/工具。实测 focus deep-link 打开 tsec/mgroup/tnode 各一层。
- 关键词是浏览器端按“默认 stopwords”复刻的分词显示；若 Mind 配置覆盖 stopwords，显示需以 Mind 侧为准（可改为由 Mind 直接回传）。

## 后续：关键词改为 Mind 回传（2026-12-20）

- 增加 `QueryKeywords` RPC（请求 query → `repeated string keywords`），由 Mind 的 `RetrievalEngine::keywords_for_query` 使用**当前 config.stopwords** 调同一个 tokenizer 返回精确 FTS 词。
- 没有给 `HelixQueryResult` 加字段：它 `reserved 15 to max`（append-only 封死），不违反 schema 约定；走独立只读 RPC（失败就 fallback，不影响主 query）。
- `QueryResponse`（Layer1/2）的 append-only field 9 也返回 retrieval_keywords；主 Anaphase 路径用 QueryKeywords RPC。
- Anaphase: `QueryResult.retrieval_keywords: Option<Vec<String>>` → `AgentContext.memory_keywords` → `memory_retrieval.keywords`；None 表示旧事件/无此事实。
- WebUI: `mem.keywords` 数组存在则直接用（`data-keywords-source="mind"`），否则兼容旧事件按默认 stopwords 复算并 title 标明 fallback。
- 重启要求：Mind 50052（新 RPC）、Anaphase 50061（新事件字段）、Cellrix 50050（显示）都要加载新构建；旧 Mind/旧事件不报错，自动 fallback。
