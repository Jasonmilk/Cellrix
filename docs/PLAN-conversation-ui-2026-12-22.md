# 对话工作台 UI 统筹 · 2026-12-22

**状态：proposal，等人类确认后才改 UI。** 这一轮先把用户思路消化清楚；不碰 DSH 的
“轨迹”功能，也不再拿“证轨”一词指上下文详情。

> **本体对齐（2026-12-22 人类纠正）**：**Lumtact（水之波光）是灵魂/设计理念本体**；
> Lumtract 是推导、校验、审计的辅助工具。以下 `lumtract/...` 只是工具与规则所在的仓库路径，
> 不表示把它当作设计师或品味权威。

## 0. 术语先钉死

| 词 | 含义 | 本轮 |
|---|---|---|
| **轨迹** | DSH 的 `轨迹`：整轮事件的正式时间线/执行视图 | **以后再说，不实现** |
| **本轮详情** | 目前右侧的 `证轨 · 上下文` 抽屉；是证据/上下文详情，**不是轨迹** | 改名为“本轮详情”，更小的技术证据入口 |
| **过程** | 消息内 `执行 N 次思考、调用 N 次工具` 的折叠；展开是扁平事件行 | 保留 DSH 形态，但记忆要回到这里可见 |
| **记忆检索** | L2 / episode 记忆的检索与注入证据 | 从“上下文注入”大标题里解放出来，归入过程 |
| **上下文注入** | DSH 的词，指 *提示上下文* 注入（不是 L2 记忆＋claim 的总称） | 之前借错了语义；不得再用它同时装 L2、claims 和记忆 |

## 1. 现状根因（已查证）

- **左栏悬空**：`#app{max-width:1320px;margin:0 auto}` 把整个网格居中；1680 宽时左侧
  从 x≈180 才开始。应只在 `#chat` 内约束对话列（760px），shell 本身必须贴边。
- **标题没用**：`header` 只有品牌 `Cellrix Helix 工作台` + 状态 pill + 主题/上下文；
  当前会话标题、模式、模型入口都不在 header。应把当前会话标题放到顶部（可用首条
  prompt 自动生成/截断，缺失时“新对话”）。
- **“下一轮”**：旧 `queueBtn`（`title=不打断当前 Step；排到本轮结束后发送`）。它不是
  “重新生成/继续/下一轮对话”，只是**忙时排队**。用户看不懂是正常的。
- **第二轮/另一条行为**：旧 `sendAction` 在 `sending===true` 时直接调 `steer_message`，
  自己都没有提示；空闲时才调 `send_message`。同一个“发送”在忙时含义变了。
- **发送失败**：2026-12-22 02:51 的 live `/api/state` 没有产生新 period，当前仍停在旧的
  3 条消息；无法从现有 UI 追溯到底收到什么 error（仅写进 `#note` 一行，之后被覆盖）。
  当前 `runSend` 在 `ok:false` 或 fetch reject 时会恢复草稿并重新启用发送，但**不保留错误、
  没有重试按钮**。
- **无法重新生成**：Cellrix 当前完全没有 `retry/regenerate` 的 UI 或 action。DSH InputBar
  则有 `retryableFailure`/`retry`；空 composer 且可重试时主按钮会变“重试”。不能假装已有能力。
- **输入区现状**：textarea + “下一轮” + “发送” 两个按钮；modelbar、foot 独立漂浮；
  没有 composer 卡片，没有发送/停止/重试一个主按钮的状态机。
- **通用上下文抽屉**：旧的 `#process`（工作过程·4项）是状态节点投影，不是会话过程；
  它最容易让人误以为还有一层“过程”。建议从主会话移出，以后归“轨迹/调试”再放。

## 2. 目标体验（按优先级）

### P0 · 先把交互说人话、能恢复

1. **删掉“下一轮”**。忙时：主按钮为 `停止`；如果仍需排队，只放一个不抢眼的
   `本轮结束后发送`（真的会排时才出现），不再用“下一轮”。
2. **一个 composer 状态机**：空闲→发送；生成中→停止；内容为空且可重试→重试；
   失败→重试发送；发送中→忙碌只读。不要同一按钮在忙时悄悄变 Steer。
3. **失败要可见、可恢复**：
   - 失败后保留草稿，在消息位置显示一条错误条（`发送失败：<code> <detail>`）；
   - 提供 `重试发送`，不依赖再次手打；
   - 把 `/api/action` 的 `error/detail/recoverable` 原样记录在一个可见/可复制的诊断里；
   - 需要先复现一次，拿到具体 error 再定根因，不在没有证据时归因。
4. **重新生成**：
   - 若 backend 有真正的 retry/continuation：使用真重试，旧回答标为 superseded；
   - 若没有：只能做 `重试上一条`（把同一条 prompt 当新 turn 重发），**不要偷偷冒充
     覆盖旧回答**。需要后端 fork/rewind 才叫“重新生成并替换”；这属于后来的轨迹/回滚层。
   - 本轮先实现“重试上一条 + 保留旧回答”，并把“真重新生成”列为待确认的后端能力。

### P1 · Shell / 布局

- `html,body` 铺满视口；`header` 全宽；顶部显示：当前对话标题、状态/运行中、主题。
- header 下面才分两列：`sidebar 280px` 从顶到底、可收起；main 区透明；只在 main 里
  center 760px 的对话列（composer 792px 可略宽）。删掉全局 `max-width:1320;margin:auto`。
- 左栏贴左、贴顶；`经历`/`主题卡` 用同一套侧栏头；不要悬空。
- 当前会话标题来自 session name/首条 prompt；不要只显示 brand。
- 把旧的全局“工作过程·4项”从主会话移出（轨迹/调试以后再放）。

### P2 · Composer（按 DSH InputBar）

参考 `dsh-client-ui-conversation/src/client/skeleton/InputBar.module.css`：
`card` 顶部 pad 8，编辑器到按钮行 gap 12，`radius=panel`，`input surface` + soft shadow；
`input` 最小高度 36，14px/24px，padding 4/8/0/14；自动长高，最大约 14 行后内部滚动。
Cellrix 用一个圆角卡片承载：textarea 自动长高 + 下方工具行（模型、上下文用量、发送/停止/重试）
+ 底部发送键区域。去掉独立“模型默认”漂浮行和旧 footer 提示；placeholder 即说明 Enter/Shift+Enter。
模型下拉放在 composer 工具行（不再在顶栏/底栏两处）。

### P3 · 语义样式（哪些是链接、标签、#标签、代码、高亮）

| 对象 | 例子 | 形态 | 不用于 |
|---|---|---|---|
| **链接** | 外部 URL、引用来源、能跳到另一轮的锚点 | 可点击、`<a>`/button 语义、accent 文字 + hover/focus 下划线 | 静态名称、仅因为字是蓝色 |
| **标签/chip** | `L2`、`Citable`、`Crystal`、`v1/s1`、`green candidate`、`budget-dropped` | 小号 flat chip，细边/浅底，非交互则 cursor default | 导航、主题归类 |
| **#标签（深底色）** | `#热力学`、`#L2`、主题卡分类、记忆主题 | 深底色的 hashtag chip；**可点击进主题/过滤**；和状态 chip 不同形 | 状态/验证标记 |
| **行内代码** | `c1`、`target`、`verify_derivation`、formula、slot id | mono + code-bg，无 hover 当链接 | URL / 主题 |
| **高亮** | 搜索命中、当前引用目标、定位节点 | 背景 tint 或 2px 地标；限时/可取消 | 用来表示“重要”一般强调 |
| **状态** | success/warn/danger、running、failed | 语义色 fg/bg 成对 + icon/text，不只靠色 | 装饰性用色 |
| **普通强调** | 粗体、标题 | typography tier | 不借用链接蓝/element 色 |

原则：**accent 只给交互/焦点；静态标签不抢正文**；颜色不承担唯一语义；所有可点击对象
必须有 hover/focus 和键盘可达；标签 vs #标签用背景深度与形状区分，不能只靠颜色。

### P4 · 把“记忆”放回过程

- 不再用大标题 `上下文注入` 统摄 claims/memory。
- `过程` 摘要：`执行 N 次思考，输出 N 段文字，调用 N 次工具，检索记忆 K/M 条，记录 N 条`。
- 展开过程里有扁平的 `记忆检索` 行（DSH 24px 行），打开即显示紧凑记忆片段；
  点击一条记忆可以在原位看它，不必跳到 `本轮详情`。
- `本轮详情` 只做技术证据：上下文 manifest、完整 trace JSON、L2 claim cards；不承担
  日常查看记忆的唯一入口。
- **真正的轨迹**（完整时间线）单独以后做，本轮不设计、不实现。

## 3. 本轮不做

- 不做 DSH 的“轨迹” tab（用户截图里的那个），不把现有详情抽屉说成轨迹。
- 不先搞 fork/rewind；不把“重试上一条”冒充真替换。
- 不动 L2 语义/存储/claims。
- 不在用户确认前改 UI 代码。

## 4. 验收

- 1440/1680 宽：侧栏 x=0、贴顶到视口底，header 全宽；chat 列 760 居中（计算过 bounding rect）。
- 只有 brand 的顶栏消失；显示当前会话标题与运行状态。
- “下一轮”字不再出现在 DOM；忙时显示停止，可排队意图写清楚。
- 发送失败：错误条 + 重试按钮；原草稿可恢复；`/api/action` 的 error 可追踪。
- 无重试后端的限制写明，不出现假的“重新生成已替换”。
- 过程展开有记忆行与紧凑片段；不依赖打开“本轮详情”。
- 语义样例页/截图：link、chip、hashtag、inline code、highlight、status 能一眼区分。
- cellrix tests + 真实 headless screenshot 两套；只读验证不碰用户窗口。

## 5. 给 db-agent 的入口

见 [db-agent Lumtact 对话工作台令牌 brief](handoff/db-agent-lumtact-conversation-tokens.md)。
db-agent 只产 Lumtact 的语义 token/规范；不改 Cellrix 布局代码、不叫“重设计品牌”。
