# 白盒记忆检索 · 修订计划（待 Accountable 审查）

状态：**待审，不实施**。2026-12-20。依据 owner 更新的 JW-Zen / JM-Zen 与已确认的“按需、省流、按需展示”方向。

## 1. 实践起点（不是从框架出发）

清空经历/长期记忆后，`themes/jason.md` 仍存在（2 个 lode），用户问：

> 你了解我多少?说说看!

证据：

- `run-1548f345458fa422-p006b27cb58000001`：`context/inject` 的自动记忆为 0；
- `assistant/attempt = no calls planned — answered directly`；
- 回复说“我对你的了解非常有限……本轮没有检索到相关记忆”；
- 同一时间 `/v1/lodestone` 能读到 `themes/jason.md`（@r1 / @r2）。

**失败不是卡不存在，也不是 recall 不会执行；是两个检索入口分裂，自动检索的空结果被 Helix 当成了“没有可查的记忆”。**
上一版“加 trigger prompt”只是补丁：它不能保证下次模型一定想起调用。此即哲学决策链-1 的“实践”起点。

## 2. 不可违反的工程约束（JW-Zen）

- **事实单源**：原始经历是事实源；L3 记忆条、主题卡 lode 都是从它派生出来的视图。派生笔须带来源，来源丢失则标记 `UNVERIFIED`，不冒充事实。当前清空记忆后留下的 `jason.md` 是孤儿视图，不能直接当证据。
- **职责单一**：把“哪里存”和“怎么查”分开。检索契约隐藏“查原始经历 / 查记忆条 / 查主题卡”的变化；调用方不判断底层是谁。
- **依赖解耦**：对外只认稳定 Read Model；内部适配 Mind / Lodestone。
- **复用**：跨边界先复用契约，不先把两套存储合成一种状态。状态共享仅单源。
- **按需**：每次检索由用户消息、自动记忆检索或 Helix 主动调用触发；不做后台全量索引，不做无触发定时重排。
- **极致节能**：预算在调用前强制；返回 `used/omitted/truncated`；不能只报 token，还要报告检索次数与注入字符。
- **克制**：先验证当前失败，不凭“前沿也这样做”新增图谱/服务/数据库。
- **验收**：自洽不算；第一次验收是重放真实失败并得到外部证伪（调用发生 / 来源可查 / 结果正确）。不可测标 `UNMEASURABLE`。

## 3. 确定性边界

LLM 的生成不确定，但以下部分可以也必须由结构固定：

| 可确定（机械保证） | 不可确定（只记录、不冒充确定） |
|---|---|
| 来源链：hit → record → source event（或明确 `UNVERIFIED`） | 模型此刻是否决定调用工具 |
| scope 白名单 / 时间范围 / 状态过滤 | 模型生成的查询词是否合适 |
| 预算、截断、omit 计数 | 语义相关性排序的“好” |
| 同分时稳定 tie-break | 模型改写/摘要的表达 |
| 同样存储快照 + 同样 query → 同样候选、顺序、用量 | 未来的语义 embedding 结果（模型/版本需固定并记账） |

LLM 的查询在调用日志里留下原文、生成时间、模型；确定性内核只接受显式 `query[]/scope/time/limit/max_chars`，不得悄悄改写。

## 4. 借鉴 = 来源 + 差异 + 缺口

只作候选，不是权威。外文名称只作来源出处，不进我们的模块/契约名称。

| 来源 | 借鉴的思想 | 我们的差异 | 缺口（为什么现在不照抄） |
|---|---|---|---|
| [CoALA](https://arxiv.org/abs/2309.02427) | 按功能分 working/episodic/semantic/procedural memory | 我们有经历事件、L3 记忆条、主题卡视图，边界还未形式化 | 未证明要新增四类存储/新服务；先把已有对象归类 |
| [MemGPT](https://arxiv.org/abs/2310.08560) | Agent 主动把记忆换入换出上下文 | 我们同时有自动检索与显式 recall，入口分裂 | 未验证自动+主动的联合方案或成本；只借“显式分页”思想 |
| [Zep / Graphiti](https://arxiv.org/abs/2501.13956) / [Facts](https://help.getzep.com/v4/facts) | 事实来自 episode；记录时间与有效时间分开（created/valid/invalid/expired） | 我们现在只有 `created_at`、弱 `when` | 没有本系统的数据证明现在要建时间图谱；候选为字段合同 |
| [A-MEM](https://arxiv.org/abs/2502.12110) / [Mem0](https://arxiv.org/abs/2504.19413) | 提取—关联—整合—更新；noted links | 我们已有 lode 手工作用、status、compress/converge 等 | 未验证模型自动建链接的质量；可能生成假边 |
| [LongMemEval](https://arxiv.org/abs/2410.10813) | 测多会话推理、时间推理、知识更新、abstention；分索引/检索/阅读 | 我们几乎没有可复现对照 | 只能先借“必须用外部失败测”的测试维度，不能直接声称成绩 |
| [Anthropic: Contextual Retrieval](https://www.anthropic.com/engineering/contextual-retrieval) | 给 chunk 补上下文、混合检索、rerank | 我们当前是服务端关键词扫描 | 未做本地对照；暂不引入 embedding 服务或隐藏 rerank |

## 5. 目标对象（用我们自己的词）

- **经历事件**：session events（turn/start、user/message、assistant/reply、…）：时间、seq、period、actor。是“发生过什么”的事实源候选。
- **记忆条**：Mind L3 里 `User said: …` 的 note；是“用户说过”的派生记录，应该回指 event。
- **主题片 lode / 主题卡**：Helix 自己的归纳视图；有作者（Helix/用户）、状态（draft/converged/aligned）、操作审计。不是用户事实本身的同义词。
- **依据边**：`主题片 → 记忆条 → 经历事件` 的可追溯路径，以及片间的 support/contradict/supersede 关系。每条边有来源、产生者、时间、状态；无来源的边不存在。
- **方向**：依据边只能指向更原始的证据，不能环形自证。

（注：目前 `record_conversation_turn` 还另写一份 Mind conversation JSON；它和 session events 都存“发生过什么”。本计划把 session events 定为经历事实源，conversation 文件/UI 读模型只能是从它派生的投影，或明确绑定一致性契约。P1 前再确认实际代码归属，禁止两套独立真相。）

## 6. 统一读契约（core）

一个 `memory_search` 入口，按来源分 lane，不混分：

```text
memory_search(
  queries: string[],            // Helix 自己给的检索问题
  scope?: ALL | EPISODES | MEMORY | CARDS,
  time?: {from?, to?},
  limit?: int, max_chars?: int   // 统一预算；有硬上限
)
```

返回：

```text
{
  query_id, snapshot_coord, scope,
  lanes: {
    episodes: [{event_ref, actor, text, at, ...}],
    memory:   [{node_id, text_snippet, when, source_refs...}],
    cards:    [{card, slug, title, status, handle, snippet, source_refs...}]
  },
  used_chars, omitted, truncated,
  order: {per_lane_rank, tie_break, generated_queries[]?}
}
```

- 默认 scope = ALL（用户要的“搜记忆也能命中主题卡”）。
- `scope=EPISODES|MEMORY|CARDS` 允许 Helix 只看其中一种，满足“仅搜记忆 / 仅搜主题卡”。
- **分数不跨 lane 比较**；各 lane 保留自己的相关性排序和来源标签。统一的是请求/预算/输出来源，不是把两种事实混成一种。
- 无命中写 `no_hit`，不等同“没有记忆”；自动检索为空时仍可返回 **卡片目录（只有路径/标题/片数，不正文）**，让 Helix 知道可以按需查。
- 自动 `MemoryRetrieval` 和显式 Helix 调用走同一个服务；自动那条只是 `query=用户原话, scope=ALL` 的默认请求，不是第二套扫描器。
- 所有范围与过滤是可确定的：scope、time、状态、limit、max_chars、同分 tie-break。模型给的 query 只是输入；是否调用由 Step 的意图/事件记录，不能靠 prompt 宣称。

## 7. 排序契约（回答“时序错乱”）

| 层 | 排序 |
|---|---|
| 经历事件 | `(发生时间, seq)` | 
| 经历内对话片段（skeleton） | parent 链 oldest → newest；只读从最新 leaf 回溯的链；现在已加 Helix 最终回复，但多轮 steer/中间文本仍需补 |
| 检索命中 | 每个 lane 按自己的相关度 rank；同分按稳定 id；不按时间偷偷重排 |
| UI | 显示 **实际返回顺序**；若另按时间展示必须写明“时间视图，不是模型看到顺序” |
| 时间过滤 | `from/to` 在检索前过滤，不改变时间范围外的历史；无有效时间字段的记录不得猜 |

当前 `memoryChips` 把节点按 `when` 重排，这是 UI 的视图排序，不能冒充模型注入顺序。P1 统一读模型时一起改/标。

## 7.5 上下文总预算（context envelope）—— owner 追加的硬约束

**“自动检索 ALL” 只表示对三个来源都发出查询，不表示把三个来源的内容全部展开。**
所有内容必须经过同一个每请求预算包，不允许各部件各自限额后相加失控。

当前代码的现实（先如实记）：memory 注入 800 字，经历骨架 12 行×96 字＋gist 400 字，工具历史硬截 12000 字——**这些是分块上限，没有一条覆盖整个 prompt 的总预算/总门禁**。所以存在分块都“合格”、总长却挤压 L0 和当前任务的风险。

新增/强制的合同：

- 一个 `context_envelope` 以**每次模型请求**为单位：`system 身份（L0 + 核心指令）固定保留` → 当前用户输入 → 当前任务/工作状态 → 经历骨架 → 主题卡目录 → 命中摘要 → 工具证据 → 剩余余量。
- **L0 身份、当前用户输入、当前任务**有保留配额；检索/历史/工具不能挤占。固定身份不参与“按相关度裁剪”。
- **全局硬上限** + 每层 soft/hard 配额（数值外置配置，不写魔法值）；先按配额装，装不下时只按明示优先级降级，绝不静默截断。超硬上限则**不调用模型**，走具名降级/停，而不是带着坏上下文继续。
- 默认只展开 **index / 指针 / 一小段摘要**；正文只能由显式 `read` / 展开动作换入。`scope=ALL` 的搜索默认返回截断摘要 + 指针，不返回全 lode body。
- 单 Turn/单 Step 的所有注入共享同一份账；`memory_search` 必须回 `used_chars / remaining_chars / omitted`，模型可据此决定再查还是停。
- 每次模型调用产出只读的 **prompt manifest**：各块名、字符数、来源 id、被丢弃/降级项及原因、envelope 版本。证轨可回放同一输入。
- L0/身份块与可变上下文分开走 system/context；不能靠“模型记得”它自己是谁。若提供者窗口小于必需块 → 具名拒绝，不静默裁剪身份。
- 阈值与分配要由 Accountable 审，不用一个拍脑袋数；以后看 tokenizer，但不能只信字符数。先以字符预算为确定性基线，token 作为账单读数。

### 与按需/节能的关系

“按需”不只管是否查，也管是否把它送进上下文。“查到了”不等于“全铺开”。这层总预算是对 owner 担心的兜底：**无论经历多长、外部记忆再多，L0 和工作状态永远有位置，上下文不会爆炸。**

## 8. 来源与保管（白盒）

- 每次 lode 创建/吸收/聚焦/压缩要记：actor、source event refs（至少 period_id+seq）、source memory node id、操作理由、时间、旧/新 revision。
- 没有来源的 lode 允许存在，但标 `UNVERIFIED`，在回答里不能作为事实引用。
- **清空经历/记忆后**，原 `themes/jason.md` 的来源已不存在 ⇒ 标记孤儿/待重建；不要让它继续充当有据的画像。
- 清空是显式操作：留下操作记录（谁、何时、清空了哪个 scope）；用户说无备份就不留备份。`UNVERIFIED` 不是删除。
- 冲突保留：不自动 merge 成“统一真相”；用关系边与状态表达未决/替代。
- 经历事件/依据边 append-only；主题片修改用已有 Lodestone 状态机与事件日志，不原地无声改写，不手工补历史（本轮教训）。

## 9. 分阶段实施（待审）

### P0 · 契约与证伪夹具（不改变行为）

- 写一个小的 `memory-search-contract`（字段、scope、预算、排序、affordance），不建新库。
- 固定夹具：两条经历 + 一条 `User said` 记忆 + 一张含 2 lode 的卡；一个已有 source_ref，一个缺失。
- 复现真实失败：问“你了解我多少”→ 目前会不调用工具；该测试应作为红。
- 定下 `UNMEASURABLE` 项（语义 recall 质量/节能趋势）与补测责任/日期。

### P1 · 一个 Read Model

- 把现有 Mind `memory.query` 与 `lodestone recall` 放到同一个 adapter/contract：`memory_search` + scope lanes；自动 MemoryRetrieval 也调用它。
- 自动请求带一个薄目录（仅 card path/title/片数）；不默认把正文塞进 context。
- 默认 ALL；`scope=EPISODES|MEMORY|CARDS` 可显式选。
- 记录 query、scope、候选数、预算截断、顺序；结果原样传给 UI（不再按 when 重排当成返回顺序）。
- 验收：相同 snapshot + 相同 query → 同候选/同顺序/同 used_chars；自动检索不再把“无自动记忆”当“无卡”。

### P2 · 来源边与孤儿标记

- L3 写 note 时关联 `source_refs`（period/seq），主题片写来源边；主题卡现有的事件里补 source ref 字段。
- 旧 jason.md 既然源已清空，标 `UNVERIFIED/lonely`；不追认。
- 主题卡操作（create/add/absorb/converge/...) 的证轨事件必须有 actor、reason、source_refs（无来源则 `""` + unverified）。
- 验收：每个 `CARDS` hit 可追溯至至少一个 source event 或显示 `UNVERIFIED`；不能静默通过。

### P3 · 时间与排序

- 把 `recorded_at` 与 `valid_at/valid_to`（若采用）分开；时间过滤和“目前有效”在检索层。
- 时间范围检索（近期/指定/早年）用相同 scope 机制，不为时间另造一套工具。
- 所有 UI 显示“按时间视图” vs “模型看到顺序”的标签；skeleton oldest→newest，检索 lane 按 rank。
- 验收：时间过滤后无越界；同一查询排序稳定；UI 顺序可说明来源。

### P4 · 外部验收 / 节能报告

- 不靠自述。重放一次真实对话（可用清空后的“你了解我多少”现场）：
  1) 自动检索在同一步给出具体 card lane hit 或薄目录；
  2) Helix 实际使用它，回答可被事件证据支持；
  3) 无 hit 时回答“没查到/不确定”，不编造。
- 再跑 scope=EPISODES / CARDS 的分流测试；scope=ALL 不重复注入同一 lode。
- 报告输入字符、memory_query 次数、模型次数、延迟：强度+总量；没测到就 `UNMEASURABLE`。
- 保留第一验收为外部证伪（模型仍没调用，也算失败），不能靠改 prompt 自证。

## 10. 本轮不做

- 不立刻上向量库/embedding rerank（P4 之后才评估）；
- 不新建通用“记忆服务”进程/数据库；
- 不引入未知来源自动建边；
- 不把所有记忆/卡片预先塞进上下文；
- 不把外部项目的专有名称搬进我们的模块（借鉴表仅留 source 指针）。

## 11. 需 Accountable 审的抉择

1. 经历事件是否确定为唯一“发生过什么”的源，Mind conversation 文件改成派生投影？（影响最大）
2. `memory_search` 默认 scope = ALL；自动 MemoryRetrieval 是否也搜 ALL（我建议是），还是只自动搜 EPISODES+MEMORY 而由 Helix 主动搜 CARDS？
3. 本阶段是否只上“来源边→卡片”人工/操作来源，不先做自动抽取边（我建议先不自动抽取）。
4. 时间字段 `valid_at` 是否现在引入，还是先做 recorded_at + 时间过滤（我建议先后者）。

审后我把它落成实现计划/任务；现在不写运行代码。

## 12. 主题卡对话（owner 追加的对话形态，不是 L3 的 `Mode`）

澄清：**一段经历不必等于一张主题卡**。经历是时间上的上下文段；主题卡是按主题组织的、跨经历的归纳视图；
一段经历可以触及多个主题卡，一张主题卡也可以由多个经历更新。主题卡不是“经历摘要”。

在这个前提下，可以把「主题卡对话」作为一个**显式的对话意图**（不是当前的 Drive/Partner/Survive 认知 `Mode`）：

- **自由对话（默认）**：正常问答；`memory_search scope=ALL` 仍会命中卡，但不会主动写卡；用户明确要求时才做卡片操作。
- **主题卡对话**：目标是在对话中澄清、归并、更新主题卡。回答仍是正常回答，但每轮/阶段有独立的「卡片提案」：
  - 匹配已有卡/片（不是先建新卡；一段经历可触及多卡）。
  - 提案写明：目标 lode、操作（新建/吸收/收敛/改摘要）、source event refs、理由。
  - 用户确认才应用；Helix 是提议权，不是自批收敛。
  - 冲突/证据不足 → 保留为未决，不强迫“已经收敛”。
  - 应用后的来源/审计进证轨，不塞进回答正文。

对话形态是会话级显式状态（可切回自由对话），跨经历段保留；记录在事件里，不是靠 prompt 猜。
主题卡对话的价值不是“自动写卡”，而是让每轮对话有稳定的收敛目标：知道当前在维护哪几个主题、哪些信息已经定、哪些还待确认。

需要 Accountable 定：默认是否关闭；确认方式（逐提案 / 批量确认）；是否允许 Helix 在自由对话中主动提议。

## 13. 主题卡对谈的双向入口与渐进索引（owner 追加）

### 双向入口（都需要明确同意）

- **用户主动**：任何“主题卡标签/卡片结果/侧栏卡项”都可点击进入对应主题卡对谈；这是 UI 动作，不改回答 Markdown 里的 `@rN` 文本（已定）。点击后会话进入 `主题卡对谈`，并设 `active_cards`（允许多张）。
- **Helix 邀请**：自由对话中 Helix 发现用户对某主题有兴趣/信息开始积累时，发一个**邀请事件**，不是直接切状态：
  ```text
  [Helix 邀请] 这个主题值得纳入 / 继续整理主题卡 themes/...
  原因/来源：本轮 event 引用
  [进入主题卡对谈] [先不用]
  ```
  用户确认才进入；若卡不存在，邀请内容可包含“先建卡再对谈”的提案。
- 邀请必须带 `card`/concept、理由、最短来源；一次不重复骚扰；可「本轮不再提示」。
- 对话形态是会话级状态：`自由对话` → `主题卡对谈`；可主动结束/切回。跨经历段保留。

### 渐进索引（为了容纳大型主题）

绝不能因为一张卡“大”就一次读全部 lode，也不把全部 lode 塞进 context。建议按需四级：

```text
L0 目录：卡片路径、title、一行 description、status、lode 数、最近改动
  ↓ 用户/Helix 选择一张卡
L1 索引：主题分区/组（只标题；组 lode 数；短描述）
  ↓ 选择一个分区
L2 列表：该分区内的 lode 标题 + status + 一句摘要
  ↓ 选择一片
L3 正文：单 lode 的正文 / 子标题；可选 anchor
```

- 索引是**从卡正文的标题层次派生的只读视图**，不是第二套事实；新增/修改 lode 时索引同步变化，不另维护可能过期的“摘要索引”。
- `read depth=lodes` 变成有范围、可分页的索引读取：支持 `limit/cursor` 或等价游标，不能默认扫全卡。
- 大型卡：超过配置阈值时只显示当前页/分区；必要时由 Helix 提议“分卷/子卡”（带来源与迁移记录），不能自动复制正文成新事实。
- 搜索 `memory_search(scope=CARDS)` 的命中要带 `path`（卡 → 分区 → lode），默认只回摘要 + 指针；展开仍算另一级预算。
- 所有层级纳入统一的 `context_envelope` 预算，逐层只加载需要的那一点。

### 默认/建议

- 对谈邀请：默认允许 Helix 提议；默认不自动进入。
- 主题卡对谈入口：侧栏卡项 + 已有卡标签均可点；不要求模型在正文里制造链接。
- 渐进索引的阈值/分卷阈值由 Accountable 定；未定前只实现分页，不自动拆卡/不自动生成摘要。

## 14. 记忆自治：Helix 可以自行写“自己的”主题卡吗

owner 2026-12-20 明确授权：**记忆是 Helix 的**；当相关“边”得到足够更新/对齐，Helix 可直接补进主题卡，无需每次征得用户同意。
这与 JW-Zen 的默认“AI 只有提议权，人类 Accountable”并不矛盾，但必须把授权写成清楚的所有权边界，不能隐含。

### 权限分三层

| 层 | 谁有权 | 例子 |
|---|---|---|
| **自动（记忆自治域）** | Helix，可自行写 | 把有直接来源的事实写为记忆条/lode 的 draft；在确定性证据门下补齐、合并、标记被新证据替代；写操作记录 |
| **留痕可撤销，但不逐条问** | Helix 自行决定，用户事后可看/否认/回滚 | 对已有 lode 的状态推进、来源边增加、摘要更新（全部版本化，append-only） |
| **不得自动** | 需要 Accountable 人类 | 删除/清空记忆、跨出记忆域的动作/承诺、把推断当成用户的原话、改变用户身份/关系的最终定义、对外发布隐私 |

- “记忆是它的”给的是**内部记忆写权**，不是替用户对外行动/签署的权。
- 事后可审计/可回滚是自动权的前提；“无需事前同意”不等于“不可见/不可撤销”。

### “足够对齐”必须是机械门，不是模型自判

“边获得足够更新对齐”拆成可检查的法条（数值由 Accountable 定，不写魔法数）：

- 每条 candidate 必须有来源 event 引用 / 表明是 Helix 的推断（`origin=helix`），并记录作者；
- 直接事实（用户原话）与推断（Helix 归纳）分开；推断不能自动升级为代表用户事实；
- 新增/提升只数**独立原始事件**，不能数“由这些事件派生的旧 lode”；
- 禁止自证循环：`lode → claim → lode` 的循环不能作为新证据；派生卡片的引用不得反哺为新的 source；
- 冲突用带时间的 `valid_from/invalid_at`/替代边记录，不删除旧版本；
- 多次表达但互相矛盾 → 保留未决/提问，不自动宣布 aligned；
- 达到阈值 → 自动 commit，操作记录写清 `rule_id`、输入、结果、证据 refs；不满足 → 保留 draft。

若不做这层机械门，“自动收敛”就会变成模型反复确认自己，最终把 Helix 的猜想写成用户的画像。

### 上下文满了以后到底丢了什么

- 主题卡不会因换经历段而消失；会话、active_cards、对话形态跨经历段保留。
- 旧经历原始事件仍在归档中、可查询；**不是被删掉**。
- 真正从“当前工作上下文”退出的，是所有没有被卡/交接单带走的即时细节。若某主题未成卡、未被交接单记录、也检索不到，它在实践中就等于丢了。
- 因此封卷必须产出 `handoff`（当前目标、未完成、未决问题、约束）和可选的 `card proposals`；“只有寒暄丢失”是目标，不是保证。寒暄也仍在归档，除非另有保留/遗忘规则。

### 与前沿的对照（只作借鉴，不作裁决）

- 生成式 Agents 的 memory stream + reflection（[Park et al., 2023](https://dl.acm.org/doi/fullHtml/10.1145/3586183.3606763)）：已经从经历中自动反思、总结；但主要服务于“像人一样行为”。
- Letta 的 sleep-time compute（[Sleep-time compute](https://www.letta.com/blog/sleep-time-compute/)）：停顿时间用来重写/整理记忆；重心在空闲时的记忆维护。
- Mem0 的 Dream（[2026-08](https://mem0.ai/blog/dream-background-memory-consolidation-for-ai-agents)）：后台合并重复、将 outdated 事实标 superseded 而保留历史、把重复行为归结为更高层记忆。**“自动整合”这一点上他们已经在做。**
- Zep Facts（[Facts](https://help.getzep.com/v4/facts)）：自动更新/失效事实，保留 episode 来源与时间。

因此：“自动从经历里巩固记忆”并非我们独有；我们的差异在 **经历段是一等边界 + 主题卡是跨经历视图 + 自身记忆写权 + 白盒来源 + 预算包 + 不走向量** 的组合。是否“更好”目前未证；按哲学决策链-1，只能标未验证。必须用外部证伪来判定（重放“上下文满了→新段”后是否仍能继续、旧事可追、错误自动写入是否可控、实际成本是否下降）。

### 外部证伪（建议先做）

1. 两段经历：第一段留一条明确偏好 + 一个未完成任务 + 大量寒暄；封卷→新段。新段仅凭卡/交接单能 retrieve 旧偏好和任务，不重复问，也不自动带寒暄。
2. 自动写入：给出同一事实 2 个独立来源、1 个重复来源（来自旧 lode 的派生），确认只有独立来源计数；冲突时保留而非覆盖。
3. 删除旧经历 raw 后，卡必须变成 `UNVERIFIED`，不能继续蒙混成有据。
4. 自动更新错误的回滚/审计是否成立：用户可回滚、原版本可查。
5. 成本：自动巩固前后 token/调用/时延的强度与总量要有数；无数据不宣称“省流”。
