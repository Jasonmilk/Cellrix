# 对话工作台 UI 统筹 · 2026-12-22

**状态：人类已授权实现（2026-12-22）。** 方案裁决保留在本文；施工边界见
[`handoff/db-agent-conversation-ui-implementation.md`](handoff/db-agent-conversation-ui-implementation.md)，
交付/验证/风险记录见 [`reviews/db-agent-ui-result-2026-12-22.md`](reviews/db-agent-ui-result-2026-12-22.md)。
不碰 DSH 的“轨迹”功能，也不再拿“证轨”一词指上下文详情。

> **本体对齐（2026-12-22 人类纠正）**：**Lumtact（水之波光）是灵魂/设计理念本体**；
> Lumtract 是推导、校验、审计的辅助工具。以下 `lumtract/...` 只是工具与规则所在的仓库路径，
> 不表示把它当作设计师或品味权威。

## 参考顺序（2026-12-22 03:13 人类补充）

**Lumtact 已覆盖的必须先按 Lumtact；没有覆盖的才允许用 DSH Claude-style、元宝 WebChat 作为
参考案例。** 参考案例是材料，不是规范；更不把它们的配色/字体/比例当成本质。

### 借鉴三件事（缺一不算数）

1. **来源**：哪一个参考、哪张截图/DOM/CSS、什么时候；能查原文就写路径。
2. **差异**：参考原作服务什么任务？Cellrix 的页面/任务是同一件事吗？不同在哪？
3. **缺口**：Lumtact 的哪一条现有约束/指南没有覆盖，所以才有资格参考？如果 Lumtact 已覆盖，
   直接服从已有约束，不“另抄一个”。

### 一条借鉴的落地顺序

```
用户的真实任务（PURPOSE，可还原成行为序列）
  → Lumtact 已覆盖的约束/指南（先查，不可跳过）
  → 缺口（写清楚没有哪条覆盖，而不是“想更好看”）
  → 外部参考（DSH Claude-style / 元宝 WebChat）
  → 保留模式、去掉皮肤：结构/交互语义可借，颜色/字体/文案/品牌不可直接搬
  → Cellrix 实现：只消费 Lumtact / 已归档的设计令牌
  → 验证 + 记录来源/差异/缺口 → 反复成立才提议升级为 [ENG] 指南或 candidate 品味原则
```

### 现在两个参考的用处（不是照抄清单）

| 参考 | 借用什么 | 不借什么 |
|---|---|---|
| DSH / dsh-claude-style | 对话流的安静层级、无框过程/思考行、24/33px 几何、扁平披露、composer 的发送/停止/重试状态机、细节的键盘/可访问语义 | 它的配色与主题皮肤、具体字号比例当教条、复制插件实现 |
| 元宝 WebChat（用户截图 2026-12-22 03:11） | 完整的全高左栏壳（品牌/新建/分组/最近/底部账户）、主区单列阅读、底部**整块**圆角 composer（输入+内嵌工具行+图标发送）、人话式过程摘要（已思考 N 次、已运行 N 次命令）、折叠后仍可扫读 | 它的绿色品牌/配色、无关的 AI 功能入口（AI生图/PPT 等）、照搬它的圆角/宽度数值；这些必须按 Cellrix 任务重新推导 |

### Lumtact 已经覆盖，不得重造

- 标签语义先按 `feedback-and-states.md §IX-07` 的**标签四型**（静态 / 可切换 / 动作跳转 /
  可移除）；视觉上再分 link / chip / hashtag / inline code / highlight，但**不得把静态标签
  做成可点击**，也不得用 `div`/`span` 冒充链接。
- 状态：`data-state` 单瞬时态（focus > active > hover > default）；`selected`/`expanded`/
  `error`/`busy` 是持久语义，不能和 hover 叠 alpha。
- 反馈：pointerdown 即应 ≤100ms；1s 无反馈＝焦虑；>10s 必须有确定性进度；失败必须给文本原因。
- 悬停四档、模态/浮层出口、焦点归还、44px 热区、`prefers-reduced-motion`、对比度、颜色非唯一通道。
- 布局：融合/排除/渐进披露、显著性预算；不要“卡片+分割线+大间距”三重重复。
- 动效/时长/状态边界：已有 `--dur-*`、`--wave-*`、`--hit-min` 等，不重起一套。

### 尚未覆盖（这些才允许参考外部）

- 对话工作台的壳层结构：全高 rail、会话标题/状态、会话切换、导航树。
- 对话 composer 的完整状态机：发送 → 生成中停止 → 可重试失败 → 排队/steer 的语义边界。
- turn 内 process 的分组/摘要/扁平事件行，以及"哪些是输出、哪些是思考、哪些是工具"的呈现。
- 记忆检索/上下文证据在对话内的直接可见入口，和 L2 claim 的显示层级。
- 对话域专用视觉语义：link / chip / hashtag（深底）/ inline code / highlight / status 的
  token 与 usage contract。
- 长会话滚动定位（"已处理 / 回到最新"等此域状态）与不同宽度的响应式密度。

> 注意：标签的**行为语义**已在 IX-07 覆盖；这里缺的是**对话域视觉角色/token**，不是另发明
> 一套可点击规则。`#标签（深底色）` 若超出四型，先说明它在四型中的归属（通常 C 动作/跳转
> 或 B 可切换），不得只靠颜色。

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

1. **删掉“下一轮”**。**后端当前没有 stop/cancel action**（见 §7）；本轮不伪造“停止”。
   空闲→发送；生成中→主按钮 `发送中…` 且不可重复提交；输入框有内容时出现次要动作
   `本轮结束后发送`（Enter 同义，且界面写明），不再悄悄走 `steer_message`；若未来保留
   “立即插话”，必须单独用一个写清后果的动词入口，绝不与发送/排队共用一个按钮。
2. **一个 composer 状态机**：空闲→发送；生成中→忙碌/排队；空输入且可重试→重试；
   失败→重试发送；发送中→忙碌只读。生成中按 Enter 只做**排队**（不静默 steer）；
   没有后端 stop 之前不提供“停止”按钮；>10s 仍显示当前步骤/已耗时。
3. **失败要可见、可恢复**：
   - 就近显示 `role="alert"` 错误条，**人话原因 + 恢复动作在前**，例如
     `发送失败：网络请求超时，草稿已保留 · 重试发送`；
   - `code / detail / recoverable / raw payload` 放在后面的折叠诊断（可复制），不抢第一眼；
   - 提供 `重试发送`，不依赖再次手打；
   - 把 `/api/action` 的 `error/detail/recoverable` 原样记录在一个可见/可复制的诊断里；
   - 需要先复现一次，拿到具体 error 再定根因，不在没有证据时归因。
4. **重新生成**：
   - 若 backend 有真正的 retry/continuation：使用真重试，旧回答标为 superseded；
   - 若没有：只能做 `重试上一条`（把同一条 prompt 当新 turn 重发），**不要偷偷冒充
     覆盖旧回答**。需要后端 fork/rewind 才叫“重新生成并替换”；这属于后来的轨迹/回滚层。
   - 本轮先实现“重试上一条 + 保留旧回答”，并把“真重新生成”列为待确认的后端能力。

### P1 · Shell / 布局

- **方案裁决（消除旧文案矛盾）**：采用“**全高左栏** + 主区局部 Header”，不做跨全宽的顶栏。
  左栏从 `y=0` 到视口底，顶部是品牌 / 新建 / 折叠；右栏顶部 Header 只属于当前会话，
  放当前会话标题、运行状态、主题。这样左栏在 0,0 与“贴顶到底”不冲突。
- `html,body` 铺满视口；主区透明；删掉全局 `#app{max-width:1320;margin:0 auto}`。
  只约束对话列：**自然语言正文约 680px（待实测 CPL/CJK 字距），代码块/表格/composer 可到
  760–792px**；760 不再默认当所有内容的 measure。
- 断点：`<1200px` 时“本轮详情”从并排改为覆盖式侧边 Sheet；`<840px` 时左栏收为抽屉、
  主区单栏限宽；不靠 1440/1680 两个尺寸撑住全部布局。
- 左栏贴左、贴顶；`经历`/`主题卡` 用同一套侧栏头；不要悬空；分组/最近/底部账户按参考壳组织。
- 当前会话标题来自 session name/首条 prompt；不要只显示 brand。
- 把旧的全局“工作过程·4项”从主会话移出（轨迹/调试以后再放）。

### P2 · Composer（按 DSH InputBar）

参考 `dsh-client-ui-conversation/src/client/skeleton/InputBar.module.css`：
`card` 顶部 pad 8，编辑器到按钮行 gap 12，`radius=panel`，`input surface` + soft shadow；
`input` 最小高度 36，14px/24px，padding 4/8/0/14；自动长高，最大约 14 行后内部滚动。
Cellrix 用一个圆角卡片承载：textarea 自动长高 + 下方工具行（模型、上下文用量、发送/停止/重试）
+ 底部发送键区域。去掉独立“模型默认”漂浮行和旧 footer 提示；placeholder 即说明 Enter/Shift+Enter。
模型下拉放在 composer 工具行（不再在顶栏/底栏两处）。
- 所有图标按钮视觉可紧凑，但**实际热区必须按 Lumtact P-010 ≥44px**（不能用 24px 替换它）；
  发送/停止/重试换态时同步换 `aria-label` / `title`，不要留旧名。
- `#transcript` 预留 `scroll-padding-bottom` ≥ composer 高；composer 自动长高时同步避让，
  键盘焦点不能落进吸底 composer 后面（WCAG 2.2 SC 2.4.11 / N-021）。
- 流式输出只在用户**本来就在底部附近**时跟随；用户向上回看时停止吸底，在 composer 上方
  显示 `回到最新 ↓`（生成中可写 `正在生成 · 回到底部 ↓`）。

### P3 · 语义样式（哪些是链接、标签、#标签、代码、高亮）

| 对象 | 例子 | 形态 | 不用于 |
|---|---|---|---|
| **链接** | 外部 URL、引用来源、能跳到另一轮的锚点 | 可点击、`<a>`/button 语义、accent 文字 + hover/focus 下划线 | 静态名称、仅因为字是蓝色 |
| **标签/chip** | `L2`、`Citable`、`Crystal`、`v1/s1`、`green candidate`、`budget-dropped` | 小号 flat chip，细边/浅底，非交互则 cursor default | 导航、主题归类 |
| **#标签（深底色）** | `#热力学`、`#L2`、主题卡分类、记忆主题 | 深底色的 hashtag chip；**可点击进主题/过滤**；和状态 chip 不同形 | 状态/验证标记 |
| **行内代码** | `c1`、`target`、`verify_derivation`、formula、slot id | mono + code-bg，无 hover 当链接 | URL / 主题 |
| **可点击 Claim/引用锚点** | 能跳转到 claim card / 轮次的 `c1`、`来源` | `<button>/<a>` 语义；mono 文本 + 链接下划线/小箭头（如 `c1 ↗`）；可聚焦 | 与普通 inline code 长得一样却可点 |
| **高亮** | 搜索命中、当前引用目标、定位节点 | 背景 tint 或 2px 地标；限时/可取消 | 用来表示“重要”一般强调 |
| **状态** | success/warn/danger、running、failed | 语义色 fg/bg 成对 + icon/text，不只靠色 | 装饰性用色 |
| **普通强调** | 粗体、标题 | typography tier | 不借用链接蓝/element 色 |

原则：**accent 只给交互/焦点；静态标签不抢正文**；颜色不承担唯一语义；所有可点击对象
必须有 hover/focus 和键盘可达；标签 vs #标签用背景深度与形状区分，不能只靠颜色。

db-agent 已把这一层落为候选 `--wb-*` 语义 token（见
[conversation-workbench-semantics.md](/Users/jason/Developer/Jasonmilk/lumtract/web-viewer/public/docs/engineering-guide/tokens/conversation-workbench-semantics.md)
与 `workbench-tokens.test.ts`）：`--wb-link* / --wb-tag-* / --wb-hashtag-* / --wb-code-* /
--wb-highlight-* / --wb-status-*` 等。Cellrix 迁移时**不再用旧 `--blue` / `--selected` / `--dim`
当角色**；状态机 / 标签四型仍按 IX-07，静态 tag 无 hover/手型。`0.5px/1px` 线宽与 D-003
的冲突仍未决，不能写成已合规。

### P4 · 把“记忆”放回过程

- 不再用大标题 `上下文注入` 统摄 claims/memory。
- `过程` 摘要按真实计数动态生成：`执行 N 次思考，输出 N 段文字，调用 N 次工具，
  检索记忆 K/M 条`，为 0 的子句省略；不用含糊的“记录 N 条”，系统备注/用户插话按实际语义命名。
- 展开过程里有扁平的 `记忆检索` 行（DSH 24px 行），打开即显示紧凑记忆片段；
  点击一条记忆可以在原位看它，不必跳到 `本轮详情`。
- 同时区分 **K 条实际注入** 与 **M−K 条因 budget-dropped 未注入**；默认先摆 K 条，
  裁掉的放次级折叠行，不拿总数糊在一起。每行有来源/时间/匹配摘要和可用的下钻动作。
- `本轮详情` 只做技术证据：上下文 manifest、完整 trace JSON、L2 claim cards；不承担
  日常查看记忆的唯一入口。作为上下文检查器，标题必须写明 `本轮详情 · Turn <id>`；
  切换轮次时同步目标，宽屏不遮暗主区，窄屏可用 Sheet；关闭/Esc 归还焦点。
- **真正的轨迹**（完整时间线）单独以后做，本轮不设计、不实现。

## 3. 本轮不做

- 不做 DSH 的“轨迹” tab（用户截图里的那个），不把现有详情抽屉说成轨迹。
- 不先搞 fork/rewind；不把“重试上一条”冒充真替换。
- 不动 L2 语义/存储/claims。
- 不在未获人类授权时改 UI 代码（2026-12-22 已授权，见顶部状态）。

## 4. 验收

- 1440/1680 宽：左栏在 x=0、y=0..视口底；主区局部 Header 显示当前会话标题/运行状态；
  对话列正文与代码/composer 宽度按上述 measure 规则居中（计算过 bounding rect）。
- 在 `<1200px` 与 `<840px` 两档验证：右侧详情不挤正文、左栏折叠成抽屉、无横向溢出。
- “下一轮”字不再出现在 DOM；生成中主按钮显示“发送中…”（后端无 stop，不伪造停止），可排队意图写清楚。
- 发送失败：错误条 + 重试按钮；原草稿可恢复；`/api/action` 的 error 可追踪。
- 无重试后端的限制写明，不出现假的“重新生成已替换”。
- `停止/cancel`：当前后端未提供，验收不要求假按钮；记录为前置。>10s 的过程显示当前步骤/已耗时；不静默卡住。
- 键盘焦点不被吸底 composer 遮住（`scroll-padding-bottom` 实测）；图标按钮实际热区 ≥44px；
  主按钮换态时 `aria-label` 同步。
- 流式输出只在底部附近自动跟随；向上阅读会停，`回到最新 ↓` 可见且可点。
- 过程展开有记忆行与紧凑片段；K 条实际注入与 M−K 条 budget-dropped 分开显示；不依赖
  打开“本轮详情”。
- a11y 验收：`#messages` 保持 `role="log"` + `aria-live="polite"`；只有错误块是 `role="alert"`；
  没有 `aria-live="assertive"` 的流；本轮详情/Esc 焦点归还；表格/链接/标签可键盘到达。
- 语义样例页/截图：link、chip、hashtag、inline code、highlight、status 能一眼区分。
- cellrix tests + 真实 headless screenshot 两套；只读验证不碰用户窗口。

## 5. 给 db-agent 的入口

见 [db-agent Lumtact 对话工作台令牌 brief](handoff/db-agent-lumtact-conversation-tokens.md)。
最初 db-agent 只产 Lumtact 的语义 token/规范、不改 Cellrix 布局代码；2026-12-22 人类另授权 db-agent
直接实现 Cellrix 对话工作台 UI（施工单见 [handoff/db-agent-conversation-ui-implementation.md](handoff/db-agent-conversation-ui-implementation.md)）。
本轮先消费已回的候选 `--wb-*` 语义层；不重起一套。

## 6. Gemini 意见裁决（2026-12-22 03:30，人类补充）

### 直接接受（已改入上面 P0–P4 / §4）

- Header/侧栏矛盾：选**全高左栏 + 主区局部 Header**，左栏从 y=0 到视口底。
- 阅读列与富媒体分离：正文约 680 / 代码表格 composer 760–792，并补 1200 / 840 断点。
- `steer` / queue / stop 不能共用按钮；错误信息**人话在前、诊断码折叠在后**。
- Composer 图标热区、`aria-label` 同步、`scroll-padding-bottom`、焦点不被吸底遮挡。
- 记忆要区分 K 注入 vs M−K dropped；`本轮详情` 以 Turn id 为标题并随选择同步。
- 增补“可点击 claim/引用锚点”的视觉区别；流式防抢滚动 + 回到最新；>10s 过程进度 +
  停止即时反馈；`role=alert` 只给错误、流仍 `role=log`（原本已有，需验证不被重渲染污染）。
- “记录 N 条”语义模糊：按真实事件类型命名（系统备注/用户插话），不假装是写记忆。
- 标签 vs hashtag 用形状/前缀而非只靠颜色：静态 tag（小圆角矩形、span、无 hover）；
  hashtag（# 前缀 + 胶囊/深底、可点击时 button/a）。

### 接受但要改写

- **HIG / M3 / CHI / PAIR 不是“判据”**：Lumtact 禁止权威推导，这些只能是 `[ENG]` 平台惯例
  参考。Apple HIG 不证“侧栏必须全高”，M3 断点也不是 `[PHYS]`；最终仍要回到 Cellrix 的
  PURPOSE/约束。
- **24px 不替代 44px**：WCAG 2.5.8 AA 最低 24×24 是外部底线，Lumtact `P-010` 是 44px 硬线；
  Cellrix 统一按 `--hit-min:44px`。
- **行宽 80/40 是 WCAG AAA 的阅读目标，不是 AA 硬门**；我们把它当 measure 实测目标，
  不冒称合规。
- `本轮详情` “非模态 Inspector”仅适用于宽屏；窄屏仍用 Sheet，且必须可 Esc、焦点归还。
  “Inspector 应总随选择同步”采纳，但需定义当前轮与标题。
- `aria-live`：`#messages` 已有 `role=log`；需要额外检查整棵 innerHTML 重写是否造成读屏
  噪音；错误只局部 `role=alert`，不能把整个流设为 assertive。

### 明确拒绝 / 不采用

- **Liquid Glass、毛玻璃、常驻模糊/透明/发光、环境动画**——不论是否“好看”，增加 GPU
  持续合成与视觉噪音，违背“闲置停、轻量”和用户红线。现有实色表面即可。
- “把 0.5px/1px hairline 当合规”：它与 Lumtact D-003 的 ≥2px 冲突**未决**；本轮不把它
  写成已合规，先颜色映射，宽度留待实机/例外裁决。
- M3 Expressive 的“取消 Assist/Suggestion chip”、外部 10% accent 面积等不能直接升为硬门
  （未测量、不是我们的约束）。
- 不引入 Apple 的 Glass 材质或 HIG 的整套工具条组件；不添加元宝的 AI 生图/PPT 等入口。
- 不把 24px、50–75 CPL 等外部数值当 `[PHYS]` 钻石；它们只是参考。

## 7. 后端能力核查（2026-12-22 03:40）

- Anaphase `ci144/server.rs` 的 action manifest：`send_message`、`steer_message`；没有
  `stop_turn` / `cancel` / `abort` 类 action。当前 `/api/state.actions` 只投影了 `send_message`。
- 因此 P0 的“发送中→停止”**不能由 Cellrix 前端口头实现**：本地隐藏 spinner/中止 fetch
  不代表服务端已停止，不能叫停止。需要 Anaphase 先补一个声明式 cancel action（本轮不在
  db-agent 的 Cellrix 施工范围）。
- 当前可做的是：删“下一轮”、忙时显式排队、移除默认 steer 的静默路径、失败错误条/重试；
  `steer_message` 是已存在的后端能力，若保留须单独显式入口，不能冒充发送/停止。
- 在 backend 加 cancel 之前，验收清单里 `停止后≤100ms` 不适用；不要写未实现的绿。
