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
