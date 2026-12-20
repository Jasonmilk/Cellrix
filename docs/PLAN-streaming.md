# 流式输出与实时渲染（2026-12-20）

状态：P1/P2 实现中；先规划，按依赖顺序走。只借 DSH/Claude Code/Codex 的结构，不抄实现。

## 0. 目标形态（借 DSH）

DSH 的要点（已读 `llm-streaming` / `conversation` 文档）：

- 模型流是 **typed delta**（text / reasoning / tool-call，带 block index 与 finish），不是纯字符串；
- **live 是 transient**：`assistant/live-chunk` 只进当前进程的可见状态，不进 durable 会话；
- **durable 是 final**：`assistant/message`/`assistant/attempt` 保存完整结算（compact stream），重放以它为准；
- 稳定 key：同一轮 live 只启动一个 Context，后续 delta 原地 update；流结束才落 durable。
- 高频 delta 用动画帧/合并发布；结构变化（开始/结束/错误）立即发布。

我们现在的差距（已确认）：

- 仅 HTTP `/v1/chat` 的 `Accept: text/event-stream` 路径给 `agent.stream_tx`；
- stdio CI-144 的 `send_message` **没有接 stream_tx、没有发 TextMessageContent**；
- Cellrix serve 的 `Live` 读取任务只保存 Snapshot，**其余 AgentEvent 直接丢弃**；
- WebUI 只有 `/api/state` 轮询与 `/api/action` 等完整 ActionResponse，没有 live 通道；
- TUI 的 `TextMessage*` 处理/增量追加代码已有（由旧 live-agent 桥用过），但直连 Anaphase 时收不到。

## 1. 方案（最小闭环）

```
模型 SSE(delta)
 → Anaphase reason_stream → StreamDelta{content,thinking}
 → stdio CI-144 AgentEvent::TextMessageContent(id=stream|thinking)
 → Cellrix serve Live 广播 → GET /api/events (SSE)
 → WebUI live state (active assistant bubble) → 下一帧重绘
 → ActionResponse 到达 → /api/state 的 durable conversation 覆盖 live
```

### P1 Anaphase：stdio 也发 live events
- `run_stdio_mode` 建一条 outbound mpsc；`handle_action` 的 `send_message` 设置 `a.stream_tx`；
- 一个转发 task 把 `StreamDelta.content` 发为 `AgentEvent::TextMessageContent{message_id:"stream"}`，
  thinking 发 `message_id:"thinking"`；结束时发 `TextMessageEnd`（thinking/stream），再发 ActionResponse；
- run_loop 在 action 等待期间 select outbound；ActionResponse 前 flush 已排队事件，保证 delta 先于 final；
- 结束指针清空 stream_tx；不把 transient delta 当持久证据。

### P2 Cellrix serve：事件总线 + SSE
- `Live` 增加 `broadcast::Sender<AgentEvent>`；读取循环对 Snapshot 更新 latest，其余事件广播；
- 新 `GET /api/events` 返回 `text/event-stream`，只转发流事件（TextMessageStart/Content/End、ToolCallStart/End），
  不重复大 Snapshot/Heartbeat；事件以 `data: <AgentEvent JSON>\n\n` 发送；
- 每 15s 发注释心跳；连接关闭/agent dead 退出；浏览器的 EventSource 自动重连；
- 原有 `/api/state`、`/api/action` 保持。

### P3 WebUI：active cell
- 打开 `EventSource("/api/events")`，`onmessage` 更新 `live={text,think,active}`；
- 普通气泡只来自 `/api/state.messages`（durable），**live 气泡只作当前活跃答**；
- 收到 delta 后用 `requestAnimationFrame` 合并渲染；每次只更新最后一个 live 节点，不重建完整 DOM；
- 思考内容放独立可折叠 `details`，正文 stream 追加；结束/ActionResponse 后等 durable messages 含该答复，
  再撤掉 live 气泡，避免重复；空答复/失败保留错误信息；
- live 状态标“生成中…”；`TextMessageEnd("thinking")` 关思考，`TextMessageEnd("stream")` 不直接关闭直到 final；
- 兼容旧事件：没有流事件时行为不变。

### P4 TUI
- stdio 的 TextMessageContent 到达后，TUI 已有的 thinking/stream 分支直接生效；验证与 final 回答不重复。
- 若要真正的工具调用流：再补 ToolCallStart/End（这一步先不做，避免把 transport 当结果）。

## 2. 判据（先写，后实现）

1. Anaphase stdio pipe 带 `Accept` 无 SSE 时也能收到 `TextMessageStart/Content/End`（若 start 发）；
2. delta 累加文本 == durable `context/inject` 之后的 reply（可接受前导/尾部空白一致化）——不许只做动画；
3. ActionResponse 必须晚于它对应的所有 delta/End（顺序可测）；
4. Cellrix `/api/events` 能收到 delta；`/api/state` 不含 transient delta 导致的重复消息；
5. 浏览器看到：发送后**首个 token 时间** < 完整回复时间；滚动跟随；发送按钮禁用到 final；
6. 失败/断线：既有 durable transcript 不丢，不产生空空气泡/不重复；
7. 不改变 record path，所有记录仍在 gitignored 的 session_events/mind store。

## 3. 非目标（本步）

- 不做 token 级 markdown 增量重排（先 pre-wrap 追加）；
- 不做 tool-call 的 delta 参数流（需要新的 transport 事实，之后单独）；
- 不替换现有 action 桥/选择轮次机制；
- 不修改用户正在运行的 50050/50061，测试用临时端口。

## 4. 交付

- 计划提交后按 P1→P2→P3 推进；每步有测试；
- 最终给：首 token 时间、delta 总量、final 一致性、WebUI/TUI 真机截图/记录。

## 5. 已落地与实测（2026-12-20 12:20）

- **Anaphase**: CI-144 stdio 的 send_message 现在接 stream_tx：标准流/思考流作为
  `TextMessageContent{message_id:"stream"|"thinking"}` 经新的 outbound mpsc 送入 run_loop；
  action 等待期间 select 写出；ActionResponse 前 drain 并在 sender 清空、bridge await 之后发送
  `TextMessageEnd`。不写 durable 事件，不改 session 格式。
- **Cellrix serve**: `Live` 的广播总线发送 AgentEvent；`GET /api/events` 是同源 EventSource；
  只转流事件，忽略 Snapshot/Heartbeat/Manifest；15s 注释心跳；旧 `/api/state` `/api/action` 不变。
- **WebUI**: EventSource 收 content 更新 `live`；rAF 合并；正文/思考分离（思考可折叠）；
  live 只放独立 #live active cell；`/api/state.messages` 出现新的 helix 记录后 live 自动撤掉；
  ActionResponse 后 6s 兜底超时；失败清 live 恢复草稿；持久气泡仍只来自 /api/state。
- **实测（临时 50057 + 独立 Mind 副本 50053，无共享写入）**:
  - 发送 STREAM_REAL_OK：`TextMessageContent` 10 条、答案 delta 16 chars、thinking 119 chars；
    首 delta 1121ms，ActionResponse 1226ms；`/api/state` 之后出现 driver+helix 两条。
  - WebUI CDP：发出后 live 气泡出现；约 1.75s 后 live 消失，messages 中有最终 `STREAM_UI2_OK`，
    无重复气泡；`localEcho` 正确消失。
  - CI-144 新判据 `live_stream_event_precedes_action_response` pass；ci144_transport 9 pass；
    anaphase lib 343 pass；Cellrix CLI 7 pass；line ratchet pass（未动基线）。
- 未做：tool-call 流（只 text/thinking）、markdown 增量重排、TextMessageStart/RunFinished 显式段。
- **需要重启 50050 serve 才加载新页面与新 SSE；重启 50061 anaphase 才有 stdio live 事件**。
  我没有重启用户 live stack。

## 6. 后续片：工具调用 live + finalize 也流（2026-12-20 12:45）

- Anaphase: `AgentLoop.agent_events` 可选直接 AgentEvent 通道；Execution 在实际执行前发
  `ToolCallStart { call_id:"tool#<i>", tool }`，成功记录/失败分支发 `ToolCallEnd { ok }`。
  stdio send_message 设置/清空它；旧调用方不设则行为不变。
- **发现并修**：tool 轮后的自然语言答复来自 Reflection 的 `reason()`（finalize），不走 `reason_stream`，
  所以之前工具后只有最终 ActionResponse、没有 live answer。Reflection 现在在 `stream_tx` 存在时
  用 `reason_stream` + reset。
- **发现并修**：模型第一轮回答是 `{"calls":...}` 计划，不是给用户看的正文。`StreamDelta.reset`
  在每个 reasoning/finalize attempt 前发；stdio bridge 按首非空字符决定 answer/plan（借用旧 live-agent
  StreamGate 的判据）：plan 不外泄，下一次 attempt 重新判。**具名局限**：真正以 `{` 开头的 natural answer
  会被当 plan 隐藏（阈值同旧 gate）；后续用更准的 structured protocol 再修。
- WebUI: 处理 `tool_call_start/end` SSE，在 live 气泡显示 `工具 calc · 进行中/成功/失败`；
  durable 到达后 live 整体撤掉（工具调用仍在证轨事件里）。
- 实测（isolated）：prompt「用 calc 算 5+6，只回复结果」→ tool start/end 各一只；不再把 plan JSON 当正文；
  之后 stream 出 `\n\n11`；ActionResponse 5553ms。WebUI CDP：看到工具 pill → 看到 13 → durable 13 出现、
  live 清空、无重复。ci144_transport 9 pass；anaphase lib 343 pass；line ratchet pass。
- 仍未做：TUI 截图式验证、TextMessageStart、RunStarted/Finished、tool arguments delta、增量 Markdown。

## 7. 修订：过程不能随 final 消失（2026-12-20 13:00）

- 反馈：live 思考/工具在 final 后消失，不符合 DSH（过程是可持续查看的 committed cells）。
- WebUI：
  - live 结束时把 `{think, tools}` 提为 `processByAnchor[anchor|text前缀]` 的 **committed process block**；
    `renderMessages` 在该 Helix 消息的正文前渲染 `<details class="mproc">`（默认收起，随时可看）。
  - 同一份 process 以 `cellrix.proc.v1` 缓存在 localStorage（限 120 条），刷新后仍显示。
  - `证轨` 抽屉现在也解析并显示 `assistant/think`、`tool/call`+`tool/result`（工具名 ✓/✗ 耗时），
    旧轮次/任意轮次都能从 session 事件重现；即使没有 memory_retrieval 也能看思考与工具。
- 实测（CDP）：calc 7+8 → final 后 messages 出现「过程 · 思考 · 工具 1」；Page.reload 后仍存在；
  真实 event 注入 `renderTrace` 显示 思考过程 / 工具调用 calc ✓ 81ms / 记忆检索。
- 仍未做：新版浏览器（非同一 localStorage）下的最新过程自动重建；TUI 过程折叠；TextMessageStart/Run。

## 8. 记忆片段进入 committed 过程（2026-12-20 13:05）

- committed process block 现在是 `{think, tools, memory, period}`：
  - 最终 durable 消息出现后，用 `/api/latest-trace`（= `/v1/sessions?limit=1` → `/v1/events`）取本轮
    `memory_retrieval`，仅当 `assistant/reply` 与最后一条 Helix 消息文本一致时挂到该消息（不按顺序乱猜）；
  - 过程摘要含 `记忆 N`；打开过程后显示 memory chips（按 memory_retrieval.nodes，全部命中）；
  - hover chip 弹出自定义浮层（正文最多 1200 字；标签省略号在 `.mlabel`，**button 本身不裁切浮层**）；
  - click chip → `showTrace(period,nodeId)` 打开证轨，自动展开并滚动到对应 node（`data-node` + focus class）。
- 新增 `HttpAnaphaseClient::latest_session_events()`（transport）和 `GET /api/latest-trace`（serve）。
- 无 memory_retrieval 的旧轮次：过程仍显示 think/tools（证轨），没有伪造记忆。
- 实测：MEMCHIP_OK 轮，committed process 显示 `过程 · 思考 · 记忆 23`（当前 store 全部命中），
  23 个 chip；hover `.memtip` display:block、宽 520px 并越过 chip 下沿（没有裁切）；click → 证轨打开、
  `details.tnode.focus=1`；reload 后仍可读。
- 边界：localStorage 的 process 缓存属于当前浏览器；服务端事实仍由每轮「证轨」实时读取。换浏览器/清缓存时，
  最新一轮会用 `/api/latest-trace` 重新补 memory。

## 9. 发送键默认 Ctrl+Enter（可配置）

- `cellrix-cli serve --send-key ctrl-enter`（默认；也接受 Cmd+Enter）或 `--send-key enter`。
  只有 `--send-key enter` 才是 Enter 发送、Shift+Enter 换行；Ctrl 模式下裸 Enter 换行。
- 快捷键处理与页脚提示一起切换；这是 WebUI 输入配置，不改协议/记录。

## 10. 忙碌时发送丢失 & 多调用实时分段（2026-12-20 16:00）

审查结论（本轮未发现后端丢消息；根因在前端 busy-gate 与实时流边界）。DSH 的 busy composer 用 queue/steer 而不静默丢弃输入；本轮取最小可靠的 queue 语义：

- **发送文字没发出去**：`sendAction()` 在 `sending=true` 时直接 return；但快捷键 handler 已经 preventDefault。
  用户在上一轮长耗时（多 LLM 调用 + 工具）期间按发送，文字留在输入框，既不发送也无提示。
  修：`sendQueue` + `runSend(text)`：
  - busy 时按发送 → 文本入队、清空输入框、note 显示「已排队 N 条，当前回复完成后自动发送」；
  - 当前 action 完整返回且 tick 完成后，自动 shift 队列并发送下一条（不丢、不覆盖新草稿）；
  - 队列上限 20；失败时保留队列并给出 note。
  - 实测：QA 忙碌期间发 QB → note 显示已排队 1 条，QA 完成后自动发送 QB，最终两条会话均有回复。
- **多次调用的实时流没有边界**：`StreamDelta.reset` 只重置服务端 gate；虽然每轮 LLM 调用都会 reset，
  `onLiveEvent` 没收到任何边界信号 → `live.think` 一直累加、`live.text` 跨调用拼接。
  修：Anaphase 在每次 reset 时发 `TextMessageStart/End`（stream + thinking），Cellrix 收到 start：
  - `stream`：清空 `live.text`（下一调用重新流式）；
  - `thinking`：把已有思考推进 `thinkSegs`，新调用另起一段；
  - `renderLive` 显示「思考过程 N 段」及每段；最终 durable 的 usage/think 分组仍是唯一事实。
  - 旧 adapter 不发 start 时退回旧行为（兼容）。
- **SSE 突发时丢增量**：broadcast 只有 256，并连 Snapshot/Heartbeat/Manifest 也塞进来，SSE 本身又过滤掉；
  多调用 thinking 小 delta 突发时易 Lag，`rx.recv()` 的 `Lagged` 被 `continue` 吞掉（现象像断流）。
  修：channel 256→2048；Snapshot 仍更新 `latest`，但不再送 broadcast；Heartbeat/Manifest 同样不入队。
- TUI 现用 `AgentEvent` 既有 `TextMessageStart/End`，未新增变体；协议逐字段一致性未改。

验证：
- 浏览器 QA/QB 忙碌发送：queue=1→自动发送成功，最终 4 条消息，note 回 `已发送`。
- live 边界注入：开头 think A + 新 call think B → `思考过程 2 段 / 调用 1, 调用 2`，stream 旧文本被清掉。
- 真实 SSE：一次调用看到 `start stream`、`start thinking` 与对应 end；多工具调用前 gate 仍抑制 JSON 计划。

## 11. 主对话改成事件流，而不是类别桶 (2026-12-20 16:40)

Owner 纠正：不要提前规定「思考过程 / 工具调用 / 记忆」的预设形状；Helix 调用 think 就在它的
时间位置显示 think，调用 tool 就显示 tool。DSH 的 flow 是按事件顺序的 Node 流，不是分类卡片。

- 新增 `buildTimeline(evs)`：按 `seq` 顺序把
  `context/inject(memory)` → `assistant/think` → `tool/call` → `tool/result` → 下一次 think …
  组成 `steps[]`；`assistant/usage` 只用于调用号/用量，不参与分类展示。
- 主对话 `processHtml(p)` 不再有「思考过程 / 工具调用 / 记忆」三个聚合 section；
  它按 `p.timeline` 顺序渲染一个个独立 `<details class="mproc">`：
  - `记忆检索`（在事件发生位置，点击它是 memory 详情/chips）
  - `思考 · 调用 N`
  - `工具 · weather ✓`
  - 下一次 `思考 · 调用 N+1`
  - 最后才是答案 .md
  点任何一步只展开这一步；不存在点“思考”把记忆也展开。
- live 流也用 `live.steps[]`，同一顺序：thinking start/content → tool start/end → 下一次 thinking。
  `renderLive` 用同一个 `processHtml(..., liveMode=true)`，所以实时与定稿的可见顺序一致。
- 旧 localStorage 里的 `p.think/tools/memory` 只作为短过渡 fallback；reload 后 latest-trace
  会重建 timeline。 
- 实测 temp 真链路（weather）的事件顺序：
  `记忆检索 25 片 → 思考·调用1 144字 → 工具·weather ✓ → 思考·调用2 425字 → 回答 → 用量`。
  Live synthetic：`思考 2字 → 工具 weather ✓ → 思考 2字`。
- 本轮未把证轨的深层 detail sections（记忆连接/组装/raw JSON）重排；它们是诊断 draw，
  主对话事件流不再受它们影响。若 owner 要把证轨也变同构 flow，下一步可把 timeline 作为证轨首屏。
