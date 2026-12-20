# Lodestone 主题卡闭环 + 树形查看 + 按需时间记忆检索 · 方案 (2026-12-20 16:08)

状态：**部分实施**（2026-12-20 16:25）：§1 创建引导 + §2 读接口/树形侧栏已落；§3 时间记忆检索未实施。事实来自 live session events、Mind lodestone 代码与 data/lodestone。

## 0. 最后对话的核对

- 15:53:06「开始! 为我建立一个主题卡!」→ Helix 只调 `lodestone op=list` → `{"cards":[],"ok":true}` →
  回答“目前没有卡，需要你告诉我主题/标题…”。
- 15:53:42「不需要,你自己写就好了! 根据你对我的记忆!」→ 再次只调 `op=list` → []；
  回答正文写了一份「**主题卡 · 你（创建者）**」（身份线/节奏/语气/关系定位/待补），
  **没有发 `add_lode` 调用**。那段只是 prose，不是 Lodestone 文档。
- 15:57:36「你现在直接展示 我的主题卡的内容给我看!」→ 只调 `list` → [] →
  回答“卡片列表是空的…之前那几轮是草稿，没有落成卡”。
- `~/.helix`/进程 cwd 已核对：Mind cwd=`helix-mind`，`data/lodestone/` 里**0 个 .md 文件**。
  即：**不是 lodestone 创建失败，而是根本没发生 create**；不是“造了卡但看不到”，是 0 张卡。
- 现有 Cellrix 没有 Lodestone/主题卡界面（Step2/3 在 2026-12-18 的 PLAN 中列「未做」）。
  只有 `lodestone` 工具（list/read/apply），没有 library 树。当前 `list` 只回卡路径字符串；
  `read depth=lodes` 回文本概览；没有给 UI 的 typed tree。

## 1. 主题卡创建闭环

根因（从现有事件可见）：`lodestone` 工具说明只说“args 必须带 card；add_lode(title,text)…”；
空库时没有告诉模型一个可用的新卡 path / 新建卡规则。模型先 list，看到 [] 后没有进入 add_lode。

方案：

1. **把“新建卡”变成一等的工具操作**（推荐 `create_card` 便利入口，内部仍是同一个 Lodestone apply）：
   - 输入：`path`（例如 `themes/jason.md`，稳定 id）、`title`、`text`；
   - `path` 必须 relative、`.md`、不可 `..`；空库允许直接创建；
   - 也可以用现有 `add_lode(card,title,text)`，但要写清“card path 不存在时 add_lode 会创建新卡”。
2. **把契约写进 prompt 的一行**（不是新协议）：
   - `op=list` 返回 paths not just names；
   - “空库且用户要建卡 → 直接 `create_card(path="themes/<slug>.md", title, text)`，不要只 list 完就停”；
   - 写入后用 `read depth=lodes` 验读，确认 slugs/状态确实出现。
3. **成功判据只认工具回执**：
   - Chat 不能把“我写了草稿”说成“已保存”；必须 `tool/result.ok=true` + 读回存在；
   - 最终消息附 `已建卡：themes/jason.md（slug）`，点击可直接打开库；
   - 失败时保留工具原错误（不出假成功）。
4. 清单/状态用 `lodestone` 自己的事实源；**不新增目录或第二份索引**，不自动每轮建卡。

验收：
- 空 store 的一轮：`list=[]` → `create_card` ok → `read=...` → Chat 有“已保存”回执；
- `data/lodestone/themes/*.md` 真存在；Cellrix 库能看到它；conversation id 不变。

## 2. 主题卡树形查看（Lodestone Library）

现状：没有树；`list_cards` 只返回路径，`read lodes` 是给模型的文本投影；
不能靠字符串猜树/状态。应先加只读结构化读模型，再做 UI。

### 读接口（只读，按需）

- Mind 加只读 `LodestoneTree`（或 `LodestoneSummary`）：
  - 输入 card path（或全库视点）
  - 输出：
    ```
    { card: "themes/jason.md", title: "...", updated_at: ...,
      lodes: [{slug,title,status:draft|converged|aligned,current:bool,
               accepted_revisions, children/links?}],
      diagnostics: [...] }
    ```
  - 直接来自 `scan` / WAL(events) / pointers，不另造 JSON 索引；`read lodes/lode/body` 保留。
- Anaphase 加只读代理：`GET /v1/lodestone/tree`、`GET /v1/lodestone/read?card=&depth=&slug=`；
- Cellrix `/api/lodestone/*` 同源代理；不新增端口，**不写文件**。

### UI（与现有经历严格分开）

左侧栏两种清单永远分开：

```
经历（session）               主题卡（Lodestone）
  ＋ 新会话                      ▼ themes/jason.md   draft
  ▸ 我回来了…                      ▼ 主题：你（创建者）  current
  ▸ 开始! 为我建立主题卡              ▸ 身份线  aligned
                                     ▸ 节奏    draft
```

- 默认只列 roots/cards（不全部展开；点击展开 → lodes → body 三段）；
- 每行显示：title、status（draft/converged/aligned）、`current` 指针、更新/最近事件时间；
- 点主题卡：右侧/主区域只读详情，显示正文、诊断、来源、历史修订入口；
- 点片上 body 才读正文（`depth=body`），不一次拉全库；
- 空库显示“还没有主题卡”，不建假卡、不把草稿伪造成卡；
- 返回/展开/折叠保持焦点，不打断对话；与现有 证轨 的“按需、可关闭”一致。
- 当前 user 的 0 卡状态下，此 UI 应该显示空态 + 「Helix 还没有建卡」而不是隐藏。

验收：
- 0 卡 → 空态；用真 `create_card` 建一张 → sidebar 出现 card → 展开出 lodes/状态 →
  点 body 可读；刷新仍存在；读失败显示 diagnostics，不静默。
- 不把 `list` 的 cards 与对话 `sessions` 混成一棵树。

## 3. 按需的时间范围记忆检索

现状：`arm_memory_retrieval` 每轮用 `self.context.user_input` 调一次 `mind query`；
没有时间参数；`memory_when(ids)` 只能在已检索节点上补时间；`recent_tail` 是环境变量隐式加 5 条；
没有 recent/range/old 模式，也无法指定早年。

方案（先工具后 UI）：

### 3.1 新 builtin `memory_search`（结构化、显式）

```
memory_search({
  query?: string,                     // 空 = 只按时间列
  from?: ISO8601 with offset,
  to?: ISO8601 with offset,
  order?: "relevance"|"newest"|"oldest",
  limit?: int,                        // 默认/上限明示
  cursor?: string
})
```

- 返回：nodes（含 id/when/tier/content 摘要）、total/exhausted/next_cursor、实际生效范围；
- `recent` 不是隐藏魔法：UI 预置 24h / 7d / 30d 会先解析成明确的 from/to 再调用；
- `早年` = `to` 早于某个显式日期 + `order:"oldest"`；没有边界就明确 absence；
- 时间过滤用 `created_at`（记录时间），UI 明示；有“内容提到的时间”与“记忆写入时间”两个概念时不混；
- 空结果返回“该范围内没有检索到”，不得推断“你没说过”（沿用 memory_when 的诚实口径）；
- 结果仍标 `when`，仍可按 source root 分组；不要把 recent_tail 自动加的结果冒充按时间搜索命中。

### 3.2 Mind 读接口

- 新增只读 `MemorySearch` RPC（或给现有查询加可选时间字段；不要复用 recent_tail gate）：
  `query + from + to + order + limit + cursor`；
- 在 storage 层按 `nodes.created_at` 做区间过滤，再与 FTS 结果求交；
- 无 query 时走时间范围列表（可只 L3 或让 tier 可指定）；
- 返回真实 total/cursor（不静默截断，不自造没有的节点）。

### 3.3 入口与证轨

- Helix 可在需要时调 `memory_search` 工具（这就是“按需”）；
- 证轨顶部 `检索关键词/范围` 显示 `from–to / recent 7d / oldest`、实际返回数、截断；
- 可选后续：composer 增加“记忆范围”控件，发送时把 from/to 作为本轮参数写入
  `send_message`，自动检索也按它过滤。先做工具，避免 UI 隐式改记忆行为。
- `recent_tail` 默认 5 条继续保留，但在证轨里标「自动 recent tail」；
  若要“只搜范围内”，工具结果和默认召回分开显示，防止误解。

验收：
- 对同一主题（例：橙子/1219）分别查 recent、指定日、早年：
  返回节点 when 全部落在范围内；total/cursor 真实；0 结果给“该范围无命中”。
- query＋时间范围取交集；空 query 范围列表按时间排序。
- 真模型一轮调 `memory_search`：token 结果在证轨可见；不调用时自动检索仍正常。

## 4. 顺序

1. **先修创建闭环**：create_card 契约/prompt + 写后验读 + Chat 真回执（最小，立刻减少“说了没落盘”）。
2. **再做 Lodestone read-only tree**：Mind structured read → Anaphase/Cellrix 代理 → 主题卡 sidebar/详情。
3. **再做 memory_search 时间过滤**：Mind RPC → builtin 工具 → 证轨范围显示 →（可选）composer 范围。
4. 不改 conversation 身份；不自动建卡；不新增索引/端口；FlowModus 契约桥仍单独下一轮。


## 实施记录（2026-12-20 16:25）

- **§1 已落（Anaphase）**：
  - `lodestone` adapter 支持 `op=create_card`（别名到既有 `add_lode`，card path 不存在时建新卡）；
  - `op=list` 空结果附带 hint：“空库：要建主题卡请用 op=create_card，card=themes/<slug>.md…”；
  - 工具提示更新为 list 不需要 card、create_card 卡路径规则、写后 read 验读、空库不得只聊天不落盘；
  - 写入回执加 `hint: 请再用 read depth=lodes 验读`。
  - 未做：未用真 LLM 重新跑创建验收（不拿真实 lodestone 做试验）；未验证模型是否一定会调用 create_card。
- **§2 已落（Anaphase + Cellrix）**：
  - Anaphase 新增只读 `GET /v1/lodestone`：无参数 → list cards + 每张 `read depth=lodes`；
    `?card=...&depth=body&slug=...` → 单卡单片的 `read`（保留既有文本 read 契约，不新增存储）。
  - Cellrix 新增 `/api/lodestone` 同源代理 + `HttpAnaphaseClient::lodestone`。
  - 左侧栏拆出独立的「主题卡」区域（与经历列表分开）：card → lode 两层树，
    lode 有 `draft/converged/aligned` 状态徽章；展开 lode 按需拉 body；刷新按钮；空态不造卡。
  - 实测（temp stack）：`GET /v1/lodestone` → `{"cards":[],"ok":true}`；页面空态文案正确；
    合成的 1 card/2 lode 数据 → 2 个 details、徽章 draft/aligned、展开 lode 的 body 请求路径正确。
  - 限制：未在真实有卡的状态下走 UI（因为现在实际 0 卡）。
- **§3 未实施**：仍需要 Mind 的带时间范围 MemorySearch RPC 与 `memory_search` builtin；当前自动检索仍是 query-only + recent_tail。
- 构建/测试：Cellrix 7 passed；Anaphase lib 343 passed。
