# db-agent 施工交接 · Cellrix 对话工作台 UI（P0–P4）

> **你是本轮 UI 实现 owner。goal-human 只做最后 review / 验收 / live 整合。**
> 你可以改 Cellrix UI 与相关测试；不要等 lead 逐步确认。遇到不可解的后端前置，
> 停下来写明 blocker，不要做假按钮。
>
> 工作目录：`/Users/jason/Developer/Jasonmilk/Cellrix`
> 基线：`Cellrix` HEAD `2c4e255` + 本交接单提交（`git log -1` 确认）。
> 关联参考仓：`/Users/jason/Developer/Jasonmilk/lumtract`（设计令牌/指南），
> `/Users/jason/Developer/Jasonmilk/anaphase-helix`（**只读，查 action；不经你手改**）。

---

## 0. 先读什么（按顺序，不要只读本文）

1. `/Users/jason/Developer/Jasonmilk/Cellrix/docs/RNA.md` · `docs/CONTRIBUTING_AI.md`
2. `/Users/jason/Developer/Jasonmilk/Cellrix/docs/PLAN-conversation-ui-2026-12-22.md`
   ——这是**最新裁决总表**；冲突时以它为准，本文是施工摘要。
3. `/Users/jason/Developer/Jasonmilk/Cellrix/docs/reviews/db-agent-workbench-review-2026-12-22.md`
4. `/Users/jason/Developer/Jasonmilk/lumtract/web-viewer/public/docs/engineering-guide/tokens/conversation-workbench-semantics.md`
   ——`--wb-*` 语义层、usage、对比度；**它是 candidate，允许 Cellrix 消费；不要改 active/signed 字段。**
5. `/Users/jason/Developer/Jasonmilk/lumtract/web-viewer/public/docs/engineering-guide/interaction/feedback-and-states.md`
   §IX-07 标签四型 / IX-04 hover / 状态；以及
   `.../layout/hierarchy-and-layers.md` 渐进披露 / 显著性预算。
6. `Cellrix/docs/PLAN-webui-theme.md`、`Cellrix/cli/src/serve.rs`（全部硬编码 HTML/CSS/JS 在此）。
7. DSH 参考源码（同机，已解出）：
   - `/tmp/dsh_chat_src/dsh-client-ui-chat/src/client/chat/{ContextInjectionRow,TurnProcessNodeView,ReasoningRow}.module.css`
   - `/tmp/dsh_more_src/dsh-client-ui-conversation/src/client/skeleton/InputBar.module.css`
   - `/tmp/dsh-claude-style` 或 GitHub `Nwflower/dsh-claude-style`（`docs/screenshots/claude-conversation-dark.png`）。
   若 /tmp 已不在，从 `/Applications/DeepSeek Harness.app/Contents/Resources/app.asar` 的
   `@deepseek-ai/dsh-client-ui-*` 重新看；不要编造。
8. 用户给的元宝 WebChat 截图：`/Users/jason/.dsh/attachments/v1/objects/13/134e4a61a2fe8bd6dcf020981bd9b054c3f7763800ab381e21005aec0d2a7d51`
   （image/webp，1582×1077 预览）。看**壳结构**：全高左栏（品牌/新建/分组/最近/底部账户）、
   主区单列、底部整块 composer（输入 + 内嵌工具行 + 图标发送）、人话过程摘要。

**参考顺序**：Lumtact 已覆盖的先服从；缺口才拿 DSH / 元宝当 `[ENG]` 参考。抄结构，不抄配色、
字体、圆角数值、文案或 AI 功能条（元宝的 AI 生图/PPT 等不加）。

---

## 1. 已定裁决（不要再开一个 design 讨论）

1. **术语**：真正的“轨迹”是 DSH 那个整轮时间线，**本轮不做**。现有右侧抽屉改名
   `本轮详情`（或 `上下文详情`），不要叫证轨。`上下文注入` 也不再用作 L2+记忆的大伞。
2. **Shell**：采用**全高左栏（y=0 到视口底）+ 主区局部 Header**，不要全局全宽 header。
   删除 `#app{max-width:1320px;margin:0 auto}` 造成的侧栏悬空；只在 main 里约束对话列。
   主区 Header 放当前会话标题 + 运行状态 + 主题；标题来自 session name 或首条 prompt，
   没有时用“新对话”。
3. **Measure**：自然语言正文约 680px（先按 680 实现，可测量调整）；代码块、表格、composer
   可到 760–792。补 `<1200px` 右详情覆盖式 Sheet、`<840px` 左栏抽屉 + 单栏。
4. **Composer 状态机（当前可做）**：
   - 删 `queueBtn` / “下一轮”文案；
   - 空闲：发送。生成中：主按钮显示“发送中…”并防重复提交；
   - 生成中如果输入框有内容：显式次要动作 `本轮结束后发送`；**Enter 同义（必须可见说明）**；
   - **不要静默调用 `steer_message`**；`steer_message` 是已声明后端能力，若保留必须单独
     显式入口（“立即插话（下一步生效）”）并写明后果，不能和发送/排队共用一个按钮；
   - **当前无 stop/cancel action，禁止伪造“停止”按钮**。真正停止需 Anaphase 先补 action，
     本轮不在 Cellrix 范围内。
   - 失败：保留草稿，在消息位置显示 `role="alert"` 错误条，**人话原因 + 恢复动作在前**：
     例 `发送失败：网络请求超时，草稿已保留 · 重试发送`；`code/detail/recoverable/raw`
     放折叠诊断，可复制；重试发送可用。
   - **没有真正 retry/continuation 前，不做“重新生成并替换”**。可做 `重试上一条`：
     把同一 prompt 当新 turn 重发、保留旧回答（明确是新的一轮）；如果本轮时间不够，
     至少先做失败发送的 `重试发送` 并写清未做项。
5. **Composer 外观**：参考 DSH `InputBar` + 元宝整块 composer：
   - 一张圆角卡片：textarea 自动长高（约 14 行上限后内部滚动）+ 内嵌工具行（模型选择、
     上下文/用量如有即可）+ 发送/排队/重试；
   - 去掉独立“模型默认”漂浮行和旧 `#foot` 提示；placeholder 说明 Enter/Shift+Enter；
   - 图标按钮视觉可以紧凑但**实际热区必须 ≥ `--hit-min` 44px**（Lumtact P-010；
     不能用 WCAG 的 24px 下限替换）；
   - 发送/排队/重试换态时同步 `aria-label` / `title`；
   - `#transcript` 的 `scroll-padding-bottom` 要 ≥ composer 当前高度；自动长高时同步，
     键盘焦点不可落进吸底 composer 背后；
   - 流式输出只有用户本来在底部附近才自动跟随；用户向上看时停止吸底，并给 `回到最新 ↓`
     （生成中可写 `正在生成 · 回到底部 ↓`）。
6. **语义 token**：用 `--wb-*` candidate 层，**不要再用旧 `--blue` / `--selected` / `--dim` 当角色**。
   - link 只给真正可跳转的 `<a>/<button>`；静态 tag 只能是 `<span>`，无 hover/手型/tabindex；
   - tag（小圆角矩形/细边/浅底）vs hashtag（# 前缀 + 深底 + 胶囊；可点时才 button/a）；
   - 可点击的 claim/citation 锚点：mono 文本 + 链接信号/小箭头 + 可聚焦，不能像普通 inline code；
   - highlight 只用于搜索命中/当前引用/定位，不是一般强调；
   - status 语义色成对 fg/bg + 文本/图标，不只靠色；
   - 0.5px/1px 内容线 vs D-003 未决：**不宣称合规，不改宽度**；颜色可以用 `--wb-border-*`；
   - 33/24/141/22/14 行/280/760/792 等长度留在 feature-local，**不要升全局 token**。
7. **过程 + 记忆**：
   - `过程` 摘要按真实计数动态：`执行 N 次思考，输出 N 段文字，调用 N 次工具，检索记忆 K/M 条`
     （为 0 的项省略）；不要用含糊“记录 N 条”，系统备注/用户插话按真实语义命名。
   - **记忆必须在过程内直接可看**：不要只在 `本轮详情` 里。展开过程有扁平 `记忆检索` 行，
     点开显示紧凑片段；不要再做一个大 `上下文注入` 当首屏标题。
   - 区分 **K 条实际注入** 与 **M−K 条 budget-dropped 未注入**；默认先摆 K 条，裁剪的
     放次级折叠；每行有 source/time/speaker/摘录和可用的下钻/展开。
   - `本轮详情` 只做技术证据（manifest、完整 trace JSON、claim cards），标题包含
     `Turn <id>` 并随选轮同步；宽屏不遮暗主区，窄屏可 Sheet，Esc/关闭归还焦点。
8. **A11y**：`#messages` 已有 `role="log"` + `aria-live="polite"`；保留并验证整棵 innerHTML
   重写是否造成读屏噪音；**只有错误条是局部 `role="alert"`**，不要把整个流设 assertive。
   标签四型/焦点/hover 四档/44px 等高优先级继续按 Lumtact。
9. **不要重的视觉**：无 Liquid Glass、毛玻璃、常驻模糊/透明/发光、环境动画；实色表面即可。
   动效只用短促状态变化，遵守 reduced-motion。没有“<10% accent 面积”硬门（未测）。

---

## 2. 任务（按顺序做，尽量每步可独立提交）

### P0a · 发送失败 & 队列语义（必须最先做）

- 找到 `sendAction` / `runSend` / `queueDraft` / `queueBtn`（在 `cli/src/serve.rs` 的 page script）。
- 用浏览器或 API 复现一次 `发送失败`，记录 `/api/action` 的原始 JSON 响应；
  **当前 live `/api/state` 看不到那次失败，未能归因**。若根因在 Anaphase / 网络，只报告，不改后端。
- 删除“下一轮”按钮/DOM/文案；把 `queueBtn` 的旧排队语义并入显式状态机（见 §1.4）。
- 新增错误条（`role=alert`），保留草稿，重试；错误码详情折叠可复制。
- 若有 retry 能力，只做“重试上一条/重试发送”，不要叫“重新生成”。
- **禁止假 stop**：没有后端 cancel action 就保留“发送中…”不可重复提交，不实现本地销号。

### P1 · Shell / 布局 / 标题

- `#app` 去掉全局居中宽度，shell 铺满视口；左栏 280px 全高；主区局部 Header。
- Header 显示当前会话标题（session name / 首条 prompt），状态/主题放得下就放；不要再只显示 brand。
- 正文 measure / 富媒体宽度分层（见 §1.3）；补 1200 / 840 断点。
- 旧的全局 `#process`（状态节点·工作过程）从主会话移出或明确收进不占位的调试入口；
  真正的“轨迹”以后做。
- 左栏用 YB 的结构：顶部品牌 + 新建 + 经历/分组，底部主题卡/账户？**保留现有功能**，
  不要为了像元宝把“主题卡”删掉；目标是全高、贴边、层级清楚，不是照抄条目。

### P2 · Composer 重构

- 按 DSH InputBar + 元宝 composer 做整块输入卡；见 §1.5。
- 统一模型选择（从独立 `#modelbar` 迁入 composer 工具行）；检查设置/模型选择调用不变。
- 输入自动长高、Enter/Shift+Enter、焦点防遮挡、滚动跟随/回到最新。
- 检查键盘可达、热区、`aria-label`、`data-state`；不增加 token 之外的新颜色。

### P3 · `--wb-*` 迁移 + 语义样式

- 替换 Cellrix 当前 `--blue/--selected/--dim/--green/...` 的角色用法为 `--wb-*`（遵循
  db-agent 迁移表；旧别名可留做兼容，但不再充当语义角色）。
- 落实 link / static tag / hashtag / inline code / code block / highlight / status / focus /
  text-selection / row-selected 的区别；从 `--wb-*` 取色，别硬编码 hex。
- 加“可点击 claim/引用”与“静态 inline code”不同的视觉与语义。
- 不要改 Lumtract 的 token 值/状态；发现候选值问题 → 报告。
- 注意 0.5/1px 宽度未决；不要把 1px 写作合规。

### P4 · 记忆回过程 + 本轮详情

- 把当前主会话的 `turnContextHtml`（上下文注入）大块改造成过程内的 `记忆检索` 行/
  紧凑上下文 body；或至少让主过程展开直接有记忆（不要只在详情抽屉）。
- `K/M` + dropped 区分；默认给 K 条可读短摘录，点开单条；不用重 modal。
- 删除/改名“上下文注入”作为大标题的用法；`本轮详情` 为本轮技术证据。
- 本轮详情按 §1.7 做 turn 标题/同步/焦点；不实现真正的“轨迹”。

### 建议拆分提交

1. P0 错误/队列状态机 + tests
2. P1 shell / header / measure + tests
3. P2 composer
4. P3 token migration
5. P4 memory-in-process / detail rename
6. screenshots/docs/report

---

## 3. 测试与验证（必须做；不能只凭“看起来对”）

- `cd /Users/jason/Developer/Jasonmilk/Cellrix`
- `cargo test -p cellrix-cli --bin cellrix-cli`（目前 10 passed）
- 至少更新/新增 `serve` 页面测试：**不能只测字符串包含**；有 DOM/行为断言更好。
- `node --check` 抽出的 script（AGENTS 的 raw string/JS escape 要求）。
- 视觉：用无头 Chrome 打开**隔离的页面**，`getComputedStyle` 验证 font-size、border、宽高；
  截图 1680 / 1440 / 1200 / 840 各一张（至少 1440/1680 + 一个窄窗）。
  - **不要碰用户正在用的 live stack/窗口**：当前 50050 / 50052 / 50061 是用户 live
    （up14 PID 见 `/tmp/helix_l2_live_up14.pid`；临时 PID 会变，别依赖 PID 文件）。
  - 不要停/重启 Anaphase `up` 或写 live DB；要跑页面就用隔离实例/端口，或先向人类/lead 请求。
  - 无头 Chrome 用临时 `--user-data-dir` 和 `--remote-debugging-port`；不要操作 user Chrome。
- `cargo test --all-features` 也跑（若耗时/失败，报告原样，不只贴绿）。
- 改 docs 时同步；如果改 Lumtract docs 记得跑它的 verify/test/build + dag。
- 若你只改了 Cellrix，不跑 Lumtract 的三闸，不要声称 Lumtract 绿。

---

## 4. 禁止 / 现在不做

- 不做 DSH “轨迹”页、fork/rewind、假“重新生成替换旧回答”。
- 不伪造 stop；不改 Anaphase action manifest（那是另一仓/另一轮）。
- 不改 `VISION.md`/DNA；不把 `--wb-*` 自签为 active，不填 signed_by/signed_at。
- 不改 L2 存储/claim 语义、不写 live DB、不重启用户的 live 栈。
- 不引入 Liquid Glass/毛玻璃/常驻模糊/发光/环境动画；不新增色相。
- 不照搬 DSH/元宝的配色、字体、圆角数值、AI 功能条。
- 不覆盖别人的未提交改动；仓库应保持干净，提交只包含你的工作。
- 不把“页面加载了/字符串存在”当完成；要给真实截图 + 行为/计算样式验证。

---

## 5. 你需要回来交什么（lead 最后 review/integration）

1. `git log --oneline` 的 commit hash（按阶段）
2. 改的文件列表 + 简短说明
3. 每条 P0–P4 的完成/未完成状态；若未完成，指出真实 blocker（例如 stop 无 action）
4. 测试命令与**原样**结果（失败的也贴）
5. 截图文件路径（1680/1440/窄窗）与 key computed style 读数
6. 未验证/风险清单（不夸绿）
7. 把同样的摘要写进 `Cellrix/docs/reviews/db-agent-ui-result-2026-12-22.md`（新文件）

**记住：你负责实现到可 review；我做最终 code review + 截图验收 + live 协调。**
如果你发现 plan 某条与当前代码/后端冲突（例如 stop、steer），**不要硬做或假装做**；
留下 blocker + 可选方案，交回来。
