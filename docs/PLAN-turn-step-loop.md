# Turn / Step 回路、信息流与输入框对齐 · 正式计划（待审查）

状态：**待审查，未执行**。2026-12-20 17:13 已与 owner 对齐命名和默认投递口径（Turn=用户轮，Step=内循环步，默认 Steer）。
参考：Claude Code [How the agent loop works](https://code.claude.com/docs/en/agent-sdk/agent-loop)、
[Interactive mode](https://code.claude.com/docs/en/interactive-mode)；本机 DSH `dsh-agent-loop` / `dsh-client-ui-chat`。

## 1. 已确认的语义

```
Turn  用户提交一条消息开始，到最终回答 / Stop / 错误结束
  Step 1：一次模型请求 + 它的 content blocks + 它触发的工具执行与结果
  Step 2：……
  Step N：没有 tool_use 的模型请求 → 最终回答 → Turn 结束
```

- 一个 Turn 可以有多个 Step；一个 Step 可能有多个 tool_use/tool_result；
- 工具结果属于发起它的 Step，是 `tool_result`，不是用户消息、不显示成用户气泡；
- 模型在一个 Step 内返回的 blocks 按原文顺序（thinking / text / tool_use）；
- 没有调用就没有那个块；不预设「思考过程 / 工具调用 / 记忆」三个固定区；
- usage 按 Step/Attempt；retry 不另起一个 Step；
- 当前说的「轮次」必须是 Turn，不是每次模型调用。

## 2. 目前为什么还是错

### 2.1 回路分叉（主题卡无法创建的直接现场）

最新（17:02 左右）「你不会用吗? 建立完主题卡了吗?」的事件：

```
usage → think → attempt(planned calls: lodestone)
→ tool/call(lodestone list) → tool/result(cards:[] + create_card hint)
→ check/status(exec_ok) → verdict Met
→ check answer.final failed: no natural-language answer
→ assistant/reply 是回退的原始工具回执
```

- 只有一次 `assistant/usage`；`list` 后 **没有第二次模型 Step**；没有 `create_card`；
- `tool/result` 是带新 hint 的；证明提示已生效，但 loop 没继续；
- 不能把「创建主题卡」当作模型不听话就结案。

代码有两条路：
- stdio `send_message`（Cellrix 用的）在 action handler 里 `for` 循环 `run_cycle_gated`；
- `/v1/chat` 用 `run_cycle_continued`。
两套「何时继续 / 如何继续」不一致，必须收成一个 **Turn runner**。

### 2.2 前端仍是「预设形状 + 晚投递输入」

- 我们上一版只把三个 category 的先后顺序排平，但仍是分类集合；没有 Step 结构；
- `live` 与 durable 的 Step 边界未统一（`TextMessageStart` 只是调用边界，不是真正的 Step 记录）；
- `sending` 在整条 `/api/action` 期间为 true；排队要等整个 Turn 结束才发，等同 Queue-next-turn，不是 DSH Steer；
- Anaphase 的 action handler 在整轮持有 agent 锁，忙时不能再收 Steer；
- `/api/latest-trace` 只取 latest **period**；如果 Turn 跨多 period，过程与 usage 会只剩最后一段。

## 3. 目标模型：一条回路，多个 Step

### 3.1 身份与持久化（不混词）

- `Turn`：用户轮身份。新增明确 `turn_id`；它不属于某个模型请求、不按重试改变。
- `Step`：每次模型请求一个 `step_id`；Step index 从 1 递增；重试是 Step 内的 attempt。
- `period_id` 现状是「一次 run_cycle 的持久化片段」，**不能再当用户轮**。
  改造后 period-record 是 Step 记录（或兼容字段）；UI 的「轮次」按 turn_id 聚合，不等同 period 列表。
- `conversation_id` 仍是经历根；不把 Turn id 混到 conversation id。
- 事件命名：新增 Turn 边界与 Step 边界（例如 `turn/start..end` 属用户轮、`step/start..end` 属模型步）；
  旧 `turn/start` 事件历史数据是 period 级，UI 读旧数据时标注 legacy step，不能把它当新 Turn。
- 绝不把内部 `继续上一目标：... / 到目前为止的工具结果：...` 当作用户消息显示；它是 loop 内部续跑上下文。

### 3.2 后端一个 TurnRunner（统一 stdio 与 HTTP）

```
run_turn(user_input):
  create turn identity
  emit turn/start + user message
  loop:
    step = run_step()             # one model request + its tool batch
    emit step/start.. blocks.. tool calls/results .. step/end
    if this step made no tool call: break
    claim next-step steers (if any) → append as user input for next Step
  emit turn/end; record conversation once
```

- stdio send_message 与 /v1/chat 都必须走这个 runner；删除/收编 stdio 里单独的 `run_cycle_gated` 循环策略。
- 不再用「重新 run_cycle、合成继续提示词」代替 Step 续跑；上一 Step 的 tool results + 原始用户目标进入下一 Step 的 context。
- Turn 内所有 Step 共享同一个 turn_id；一轮结束只在无 tool call 的 Step（或 Stop/错误）之后发生。
- 不允许：`list` 后无下一模型请求 → answer.final 失败 → 原始回执当回答。
  若模型没有从工具结果继续，必须有具名错误/重试策略，不能静默结束。

### 3.3 工具与记忆的位置

- `tool_use/tool_result` 就在发起它的 Step 内；
- `context/inject` (memory retrieval) 放在它实际发生的位置（通常在第一步之前），不单独成为固定 section；
- `verdict/check/status` 等内部审计默认不进入主对话，留在证轨；
- usage：每个 Step/attempt 记账；汇总到 Turn/Turn 结果，不另外制造「usage 分类」。

## 4. 信息流展示

### 4.1 主对话结构

```
[用户消息]  （右气泡）

Turn
  Step 1   [thinking if any] [text if any] [tool_use … → tool_result]
  Step 2   [thinking if any] [text if any] [tool_use … → tool_result]
  Step 3   [thinking if any] [text if any]      ← final answer（Markdown 正常显示）
  ─ usage: 3 steps / model / tokens（可折叠）
```

- Step 是真实的循环单位，不按类型聚合；
- 所有 blocks 保留原始顺序，中间 text 不吞（若模型在 tool_use 前说了一句话，它就在那里）；
- 工具调用与结果嵌套在它所属 Step 的 tool_use 下；点击才展开参数/结果；不把 tool_result 当 user bubble；
- 没有 think/tool 的 Step 不显示空块；不能硬编码数量/固定阶段；
- Step 标题有 `step index`、耗时/模型（可从 usage join，没有就省略，不伪造）；
- 已完成 Turn 可整体折叠；展开仍是 Step 列表，不能按类型分组。最后一个答复永远可见；
  （默认折叠策略待 owner 最后确认：推荐完成后折叠过程、保留最终回答。）
- live 流与 durable 用同一结构：当前 Step 先出现，thinking/text 增量填充，工具执行后补 result，
  进入下一 Step 时新建 Step 块；定稿时只把同一 step 的 live 内容替换为 durable 记录，不能重排。

### 4.2 证轨

- 证轨作为深层诊断面板保留 memory edges / assembly / raw JSON；
- 顶层也以同样的 Step 顺序开始，不能回退成「思考过程/工具调用/记忆」三个固定 sections。
- 如果要做独立 transcript viewer，它也是同一节点流的另一种粒度，不另造事实。

## 5. 输入框与 loop

已确认默认：**运行中提交 = Steer（下一 Step 生效）**；另提供 **Queue next turn**；Stop 保留队列。

### 5.1 模型

- `send_message` 类 action 的语义要拆：
  - Turn 空闲 → 启动新 Turn；
  - Turn 运行 → 默认写入 Step inbox（下一 Step），显式 `next_turn` 写 Turn inbox；
  - 成功入队就返回 receipt（消息 id、投递位置），不要在整轮期间阻塞调用线程。
- TurnRunner 在 Step 边界 claim next-step 输入：上一次 Step 的 tool batch 完成 → 下一模型请求的 context 里看到这条用户消息；
- 同一 Step 内多个 tool calls 仍按批次完成，再投递 steer。
- Queue(next turn) 在 Turn 边界 claim。
- Stop：中止当前 Step/当前工具（尽量保留已流出的文本与本 Turn 的事实），已经排队的内容保留并继续按规则投递；
- 每个 Turn 最多只有一个 active model step；不能并发跑两个 Turn 修改同一 agent context。

### 5.2 UI

- 输入框在 Turn 运行中保持可编辑；不发 disabled；发送/Stop 是同一个 slot 的可切换态（空 draft 显示 Stop，有 draft 或 idle 显示 Send）；
- 提交后先在界面显示 **pending 行（灰）**，承认 receipt 成为 inbox/steer 项；
- 真正被 Step claim 时才成为该 Step 的真实 user message（进入信息流）；未投递不伪装成已发送；
- Queue next turn 与 Steer next step 明确标签，不靠 Enter 猜；
- 快捷键：默认 Ctrl+Enter（此前已定）——运行中用它发送就是 Steer；另提供明确 Queue；Esc/Stop 取消。
- 现有 `sendQueue` 是整轮之后排队，不符合 Steer；要被 inbox+steer 取代。
- 断线/reload：pending 来自 durable inbox，不靠浏览器 localStorage；重连能看到队列与位置。

## 6. 主题卡创建的验收（与 loop 修复绑定）

- 用户提出建卡后，同一个 Turn 内：
  Step1 `list` → tool_result 空；
  Step2 必须收到结果和 hint，调用 `create_card`/`add_lode`；
  tool_result 成功 → Step3 `read depth=lodes` 验读 → 最终文字回复；
- 界面按 Step 显示这些调用；只有 `create_card` 真实成功 + `read` 可见，才算已建立；
- `data/lodestone/themes/*.md` 实际存在；Cellrix 主题卡树可读；
- 不允许「工具已执行但未生成自然语言答复，以下是原始回执」被当作正常回答；
- 若模型真的不调用工具：消息必须清楚说未建（上述现象说明 loop 没继续，先修 loop，不靠加提示词掩盖）。
- `create_card` alias / hint 保留；但它们是辅助，不是根因修复。

## 7. 迁移与兼容

- 旧 events：当前 `turn/start`/`turn/end` rows 是 per-run_cycle 的旧形状；读旧数据时明确 legacy；
- 保留旧 session 文件可读性；新 Turn id/Step id 是加法，不修改旧文件；
- 旧 localStorage `processByAnchor` 清除/降级：不得用旧分类结构污染新 Step 流；
- `/api/latest-trace` 的「latest period」语义要改：Turn 跨 Step 后必须取全 Turn；一次取一个 Turn 的 steps；
- panel/session list 的「轮次」从 period 改为 Turn 聚合；`/v1/sessions` 现有 API 不直接删，加聚合层；
- 这是较大改动，先改 loop 与数据层，再换 UI；不同时大改所有面板。

## 7.5 17:20 试切结论（已回退，不提交）

只把 stdio 的 `run_cycle_gated` 调用切到 `run_cycle_continued` 试了一轮：
- loop 确实出现了第二 period，但它是合成的「继续上一目标：…」会话，预览变成一条新的伪用户轮；
- 模型在第二 period 仍拒绝调用 create_card（它的 think 说「instructions say I cannot call tools again」），
  所以「换调用」不是根治；
- 一次真实发送从 10 秒内变成 >15 秒，Cellrix `/api/action` 返回 `I/O error: action response timeout`。
因此该试切已 `git restore`，没有提交。这证明 **P0 必须同时重做 Step 边界与 inbox/receipt**，
不能把输入框留到最后；`run_cycle_continued` 的「新建 period + 合成提示词」也不能直接当 Step 模型。

## 8. 阶段与验收（待你审）

**输入框不是 UI 收尾项**：它是 TurnRunner 的一等输入面，P0 就要能接收 steer、返回 receipt、在 Step 边界 claim；
不允许长时间阻塞 `/api/action` 到 HTTP timeout 才算发送成功。

1. **P0 loop 收口 + 输入契约**：TurnRunner 一 Turn 多 Step（无 synthetic 用户消息）；
   stdio 与 /v1/chat 共路；inbox action 的 accept/receipt 与执行完成解耦；Step 边界 claim Steer；Queue 留 Turn 边界。
   验收：list 后同 Turn 继续；运行中发第二条 → 第二 Step 前模型看到，发送立即有 receipt 不超时；
   Turn 列表只加一条用户轮（不把 Step 或「继续上一目标」算新轮）。
2. **P1 数据层**：turn_id/step_id 持久化；/v1/sessions 按 Turn 聚合；旧数据兼容；
   验收：一个 Turn 3 个 Step，UI 列表只有 1 个「轮次」，展开有 3 个 Step。
3. **P2 UI 信息流**：Step 信息流 + live/durable 同构；移除类别桶；证轨首屏同样按 Step；
   验收：真实 weather 轮的 Step1 think/tool → Step2 think → final，顺序与 seq 一致。
4. **P3 输入 UI**：pending 行、收据、Stop、Queue/Steer 标签、reload 恢复；
   验收：pending 变正式时位置正确；Queue 等 Turn 结束；Stop 保留队列；不丢字。
5. **P4 主题卡实链**：以上完成后重跑真实建卡验收。

每个阶段有可失败的判据后才动下一阶段；不一次性重写全部 UI。

## 9. 实施记录 · P0 第一刀（2026-12-20 17:35）

已实现并验证：
- **工具结果后不再直接定稿**：`Execution + Success` 从 `Reflection` 改为回到 `Reasoning`，成为同 Turn 的下一 Step；
  每步在状态循环里加上限（`7 + 3×cycle_cap` 次 state visit）；不再靠 `run_cycle_continued` 的新 period + 合成「继续上一目标」文本。
- **同一 Turn 的 turn/start/user/message/context/inject 只发一次**（`turn_started`），Step 由 `assistant/usage` 序号标记；此前重进 Reasoning 会重复发一条 user/message。
- **Step 间工具结果历史**：`turn_tool_history` 累积结果并进入下一次 Reasoning prompt（最多 12000 字）；原有 `context.evidence` 只保留当前批，不能当历史。
- **最终回答接受后清 `calls`**：`/v1/chat` 的 continued 不再在该 Turn 后再造合成 step。
- **UI 加 `Step N` 标题**（由实际 usage 边界生成）；live 的 step 计数同样由每次 `text_message_start(thinking)` 递增。
- **默认 stdio 动作等待 15s→120s（临时）**：多 Step 一轮实测超过 15s，旧上限会把成功轮显示成 timeout；
  这是 interim，**不是** receipt/inbox 实现。真正的 accept/receipt 与完成事件分离仍待做。
- **实测**：真实建卡轮走成 `create_card` + `read` 同 Step 的 2 次工具、随后 Reason/Reflection 定稿；
  `helix-mind/data/lodestone/themes/jason.md` 实际创建（1182 bytes），没有再 fallback。
  随后「读主题卡」轮 34 events、5 usage、4 tool calls、**1 个 turn/start**，正常 19.7s 完成。
- 测试：Cellrix 7 passed；Anaphase 343 passed。
- **尚未做**：Step 的持久 `step_id`、turn_id 新身份、inbox receipt / Steer / Queue next turn / Stop、UI pending 行。
  因此不能宣称 P0 全绿；下一刀是输入契约（inbox + receipt）和 Step 身份。
- 注：第一刀选择把 `period_id` 继续绑定一个**用户 Turn**（不是原计划里设想的 Step record），Step 暂由 usage/attempt 边界推导；
  这样无需把已有会话列表拆成多轮。若 P1 引入显式 step_id，需要同步更新 plan 的 3.1 与 UI 聚合。

## 10. 按需主题卡检索：注意力预算（owner 17:49 确认）

省流不只是 token 成本，也是注意力和专注度：给模型无关的童年经历、电脑配置，即使窗口装得下，
也会稀释它当前要解决的问题。因此这次不是「摘要压缩整张卡」，而是 **Helix 自己决定查什么、
只取最小充分证据**。

- 检索单元 = **lode**（可独立取用的小片），不是 card 全文，也不是「lode 目录列表」。
- `lodestone.recall` 接自由查询；可一次传多个 query（例如「喜欢的水果」+「过敏/忌口」），
  也可以看结果后在同一个 Turn 的下一 Step 再补查（「不喜欢的水果」等），由 Helix 决定。
- 返回：相关 lode 的摘要 + 稳定定位（card/slug）+ 来源/证据指针 + 状态；无关 lode 不返回。
- 无命中就明确空结果；**不得自动退回整卡**填充。需要正文再由 Helix 精确 `read(card, slug)`。
- 有 `limit/max_chars` 与 `used_chars / omitted / truncated` 读数；Helix 可根据读数决定继续或收手。
- 顶层 card index 尽量轻：title / description / status / lode count；目录本身也按需读取，不常驻注入。
- 质量目标：**precision > recall**，最小充分证据优于「尽量找全」；返回内容要短、分组去重、原因可见。
- 这些 recall/read 是真实 tool call：按 Step 进对话流和证轨，展示查了什么、命中哪一片、来源；正文默认折叠。
- 这同时改了「自动 memory context 先于 reasoning」的默认假设：主题卡内容由 Helix 在需要时主动取，
  不是系统每轮预先替它取好一堆。

## 11. 实施记录 · Helix 自主按需回忆（2026-12-20 17:59）

- Anaphase `lodestone` 新增 `op=recall`（无新 gRPC 字段）：`query` 或 `queries[]`，可选 `card/limit/max_chars`。
  - 服务端只读扫主题卡 lodes，按本问题词项打分；只把命中 lode 的**单行摘要**放进结果，不把整卡正文注入 context；
  - 返回 `hits[{card,slug,title,status,handle,snippet,score}]` + `queries/total_hits/omitted/used_chars/truncated/scanned_cards/scanned_lodes`；
  - 无命中只返回空 hits + hint，不自动加载整卡；没有命中就明确无记录。
  - 一次调用可带多个 query（水果+过敏），看结果后可同 Turn 下一步再 recall；要正文再 `read(slug)`。
- prompt（main.rs）把 recall 放在首选：只有不知道 card 名才 list，不再先 list/read 全卡。
- Cellrix 对话流程、证轨工具列表不再显示泛称「工具 · lodestone」，而显示语义操作：
  `主题卡 · 按需回忆 · 喜欢的水果 / 过敏` / `主题卡 · 建卡 · themes/jason.md` / `主题卡 · 读取 · ...`；
  参数、完整结果仍可展开。
- 真实测试：`queries:["喜欢的水果","过敏"]` 一次回忆 → 只命中 `喜欢的水果：橙子`（`used_chars:33`，扫描 2 lodes），没有过敏记录；
  Helix 回答橙子并明确说无过敏记录，没有把整卡塞入也**没有编造**；耗时 7.6s，1 个 Turn。
- 未做：真正的语义检索/向量或索引加速（当前是服务端关键词打分扫 lode）；来源 memory evidence_id 的强 provenance、冲突边、保管规则；
  `recall` 结果暂没有 matched_queries 分组。

## 12. 标签化：每个事件带身份，不是混在正文里 (owner 18:22)

Owner 要的不只是把 thinking 展示出来，而是 **所有东西都要有来源/类型标签**，能一眼分清：
哪些是 content（模型/用户/工具产生的内容），哪些是工具，哪些是框架预置的标签（Step、状态、操作名、truncation 等）。

- 每个可见节点必须有类型/来源，至少能分：
  用户 / 模型思考（reserved thinking）/ 模型文本 / 模型意图(tool plan) / 工具调用 / 工具结果 / 记忆或卡内容 / 运行器或系统策略 / 框架结构。
- **“思考”“Step 1”“工具调用”“按需回忆”“draft”“@r1”都是标签**，不是正文；正文保持原文，
  标签不冒充角色发言。标签应由结构化事件字段产生，不从文本里猜。
- 运行器事件（解析 tool plan、截断、禁止继续调工具、最终整理、重试、校验）必须带“框架”来源；
  不能伪装成 Helix 的思考。会影响模型下一步行为的事件必须能在主流程看见或明确入口到证轨。
- 模型的 tool plan 不静默丢弃、也不原样漏 JSON；显示为“模型意图”节点（工具名+操作+参数摘要），
  原始内容/解析结果可在证轨查；解析失败也不应消失。
- `@r1` 这类 handle 作为**可点击的标签**：显示别名，tooltip/打开能看到指向的 card/slug/title/status；
  不把 alias 当普通正文；底层 slug 仍可看。
- 标签是 UI/协议层的展示，不往模型发送文本里注入标签词（除非工具 schema 本身定义）。
- 标签样式需区分来源（模型/工具/系统）、类型与纯正文；状态徽章用语义颜色，不改变正文。
- 证轨里保留原始 JSON/文本；标签层可以折叠。折叠不得让来源、策略与 tool plan 消失不可查。

## 13. 标签化 UI 实施记录（2026-12-20 18:30）

- 新增 token-driven chips：`.tag` / `tag-model` / `tag-tool` / `tag-memory` / `tag-frame` / `tag-intent` / `.htag`，
  复用 `--chip-bg/--chip-border/--violet/--blue/--green/--line-strong`，跟随 light/dark/auto 主题；不硬编码颜色。
- Step 标题带 [框架] 标签；思考带 [模型 · 思考]；工具带 [主题卡]/[工具]；记忆带 [记忆]；
  `assistant/attempt` 变成 [框架] [意图解析] 的 `.tnote`（如 `planned calls: lodestone`），不再静默消失。
- `@rN` 在展开的工具结果 JSON 中用 `.htag` pills 展示（不是普通正文）。
- 首次渲染样式实测：Step1 模型思考 → 框架意图解析 → 主题卡·按需回忆 → 记忆 = 24 片 → Step2 思考 → ...
  （按现有事件序）；工具栏 lodeOpName 的 HTML 转义已修，不会把 `<span class=…>` 当文本显示。
- 未做：完整证轨按 Step 重排（仍是旧 tsec 分类区）；运行器“不允许再调用工具/最终整理”仍没有成为独立事件；
  handle 标签暂只有 tooltip、没有点击定位到 lode/证轨。

## 14. 证轨按 Step 事件流（2026-12-20 18:37）

- `renderTrace` 顶部现在也用 `buildTimeline(evs)` + `processHtml`，按同一 Step 顺序展示：
  think / framework attempt / tool op / memory；旧的「思考过程」「工具调用」两个分类汇总区已删除。
- 证轨保留深层面板：原始 memory_retrieval、记忆连接、组装读数、模型用量、原始 JSON；这些是证据附件，不是主信息流。
- 焦点定位：processHtml 的 tool details 带 `data-tool`，`traceFocus` 优先找同一节点。
- 标签、@rN chip、Step 顺序在对话流与证轨复用同一渲染器。
- 未做：运行器策略事件（禁止再调工具/最终整理）仍无独立事件；@rN 暂只 tooltip 不可点击；inbox/receipt/Steer 仍未做。

## 15. @rN handle 标签可操作（2026-12-20 18:45）

- `.htag` 现在带 `role=button tabindex=0 data-h="@rN"`；processHtml 的 `.mprocs` 带 `data-period`。
- 点击或 Enter/Space 一个 `@rN` → `showTrace(period)` 打开该轮证轨。
- 仍未做：按 handle 精确定位到该 lode/该 hit（当前只到证轨）；不改变 raw JSON 中 handle 的原文。

## 16. 输入契约第一刀：receipt + Steer 下一 Step（2026-12-20 18:52）

- `send_message` 的 stdio handler 立即返回 `accepted`；Turn 在 `tokio::spawn` 后台执行（用 OwnedMutexGuard），
  run_loop 继续读取下一条动作，不再被整轮阻塞。
- 新 action `steer_message`（manifest 已声明）只在 agent 忙时入队；否则返回 `no active turn`。
- AgentContext 增加 `steer_inbox: Arc<Mutex<Vec<String>>>` + `steer_messages`；在 state loop 进入 Reasoning 前 claim，
  以 `user/message {steer:true}` 事件写入并在该 Step / 后续 Step prompt 中出现（`[user messages sent while this Turn was running]`）。
- Reflection finalize prompt 使用含 steer 的 `steered_input`；否则虽在 Reasoning 收到 Steer，最终化仍用原问题（实测会违背 Steer）。
- Cellrix 忙时输入框 send → `steer_message` action，不再是 sendQueue；note「已 Steer：下一个 Step 生效」。
  `runSend` 在 accepted 后轮询状态直到出现新 Helix 消息才释放 `sending` / 发下一次。
- 对话流 + 证轨：`user/message {steer:true}` → `[用户] [Steer] 文本` 节点，仍在 Step 流里。
- 实测（Tuck up, Mind degraded Noop）：weather turn 第1步运行中发 steer「只回复收到」→ 第二 Step think 看到，
  **最终回答 = 收到**（修复前最终化只回原问题天气）；receipt 立即返回，未再等 15s。
- 未做：Queue next turn 标签/按钮；Stop；pending 行富样式；未 claim 的 steer 在无工具 Step 结束后的处置。
  另外验证时发现 Mind 50052 无法重启：WAL hash chain broken at segment 0 record 15017——需要单独处理，不是本功能改动导致的代码问题。

## 17. Pending Steer + 显式 Queue next turn（2026-12-20 19:38）

- 忙时提交仍走 Steer：接受后在 live 消息上方显示 `[用户] [Steer · 等待下一个 Step] 原文`，Step 定稿后由 tick 清除。
- 新增 composer「下一轮」按钮/queueDraft：不打断当前 Step，写入 sendQueue；live 显示 `[用户] [Queue · 下一轮] 原文`；
  当前 turn 完成后 runSend 自动按 FIFO 启动下一条。
- Queue 与 Steer 都只是接受后的 pending 展示，真正 Steer claim 仍只在 Step 边界（含 Reflection 前 no-tool 的 re-entry）。
- 按 owner：**不把 @rN 标签化扩展到回答正文 Markdown**（避免和 markdown 高亮张力）；仅工具结果/证轨里已有 htag 不动。
- 未完成：Stop（还需后端 cancellation）。
