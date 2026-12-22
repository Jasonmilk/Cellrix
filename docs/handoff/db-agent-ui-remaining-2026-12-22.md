# db-agent 剩余任务 · Cellrix 对话工作台（2026-12-22）

> 你是实现 owner；lead 做最终审查与 live 验收。先读：
> - `docs/PLAN-conversation-ui-2026-12-22.md`
> - `docs/reviews/lead-final-review-2026-12-22.md`（lead 的完整复核，含测试更正）
> - `docs/handoff/db-agent-conversation-ui-implementation.md`（原施工边界）
>
> **当前基线：`8416860`**（lead 已恢复中文 README、删除 Cellrix `AGENTS.md`；
> 你不需要重建 `AGENTS.md`，不要恢复被删的 169 行旧文档，也不要改 README.zh-CN.md。）
> live up15 已经在跑你交付的 `d44decb`；**不要触碰 50050/50052/50061 或 live DB**。
> 新工作只用隔离端口/临时 Chrome profile，完成后交回 lead 做 live 复验。

## 已完成，不要重做

- P1 壳 / P2 composer / P3 `--wb-*` 迁移 / P4 记忆回过程。
- P0 的失败发送：草稿保留、错误条、`重试发送`、折叠诊断、显式队列、无静默 steer、无假 stop。
- 不要重新引入：`下一轮`、静默 `steer_message`、假 stop、真“重新生成并替换”的承诺、
  Liquid Glass/模糊发光、旧 `--blue/--dim/--selected` 语义角色、`AGENTS.md`。

## R1（优先）· 补“重试上一条” —— 明确是**新 turn**，不冒充重新生成

原 handoff 承诺的 P0 项尚未做。现在补上，但语义必须诚实：

- 在**最近一条已完成的 Helix 回答**旁给一个次要动作 **`重试上一条`**（或 `再答一次`；
  **不要叫“重新生成”**）。
- 点击后：取该回答前一条 driver 消息的原文，经现有 `/api/action send_message` 作为**新的一轮**
  发送。**旧回答保留**，新回答追加在后面；不得删改/覆盖旧 turn，也不得假装后端支持 fork/rewind。
- 若当前 `sending` 或队列在工作：按钮不可用，或把同一原文加入显式队列（复用现有 queue）；
  不得绕过队列直发。空文本/无前置 driver 文本时不显示按钮。
- 按钮语义：原生 `<button>` + aria-label + ≥44px 实际热区（视觉可小）；只放在 last settled
  assistant reply，不要在每条历史回答上重复堆按钮。样式用 `--wb-*`，不要硬编码 hex。
- 不改后端 `/api/action` shape，不改 Anaphase。

**要测**（至少）：
1. 初始正确显示；点击发出一次 `send_message`（参数仍是 `parameters:{message:text}`）；
2. 旧回答仍在 DOM、新请求作为新 turn/队列走；不会产生两次发送；
3. 忙时点击/Enter 的行为符合上面的规则；
4. 没有前置 prompt 或无回答时按钮不显示；
5. 截图 1440 或 1680 + 原样测试输出。

## R2 · 把报告里承认未验证的边界变成实测/明示

原报告说“20s timeout 分支只代码审查”“20 条队列上限未压测”“读屏重播未实测”。
至少做前两项的可重复验证；第三项做力所能及的 a11y 检查并如实标注（无真实读屏器仍可写
“unverified”，不要冒称）：

- **20s timeout**：隔离页面/脚本里让 `/api/action` 挂起，验证 20s 后进入失败态、草稿保留、
  可重试；注意区分 `ok:false`、network error、timeout 三种 `error/code`，确保重试不清空
  对应用户文本。若用临时 CDP/JS 脚本，留证据路径或把可重复步骤写进结果。
- **队列**：验证到 20 条上限的提示与之后的处理；失败时 `sendQueue` 不丢、下一条不会越界
  发送；无重复 `send_message`。
- **a11y/live region**：检查 `#messages`（role=log, aria-live=polite）与错误 `role=alert`
  在流式/重渲染下是否会被读屏重复播报；可以看 Chromium accessibility tree / DOM mutation。
  如果无真实读屏器不能确认，写 `unverified`，并给出建议（如只追加新消息而非整块重写）。
- 新增页面契约测试/行为测试；不能只测字符串包含。

## R3 · Lumtract 快照漂移收尾（你上一份 token 交付造成的）

`a15dd77` 修改了 `web-viewer/src/design/tokens.ts` 和 `lumtact-tokens.css`；active 快照
`lumtract@1.2.0+2026-12-20` 的 `sources_sha256` 现在 6/8。**这不是“既有 clay 漂移”**：
我在基线/当前对照确认，改动的正是这两个文件。

- 按 Lumtract `AGENTS.md`：先 `npm run derive:fork -- <id> --version <next> --date 2026-12-22`
  或从当前正确规则派生一个快照，记录 `--wb-*` 语义层为候选输入；或写出明确的 manifest 说明
  为什么 active 快照仍代表旧输入（不推荐拖）。
- 不要自批 candidate→active，不填 `signed_by/signed_at`；那是人类红线。
- 完成后跑 Lumtract `verify` / `test` / `build` / dag，原样报告（它当前 208/209；不能把它
  写成全绿）。
- 只改必要 Lumtract 文件；不改 Cellrix UI（R1/R2）内容。

## R4 · all-features 的基线红（清理/说明，不与 UI 回归混淆）

我 `--no-fail-fast` 在 `afda660` 与当前都见到 4 条基线红（你的报告只看到 fail-fast 的第 1 条）：

1. `isomorphism_no_fact_reads_in_the_paint_layer::app_direct_reads_never_outgrow_the_sealed_baseline`
2. `no_byte_slices_on_text::no_byte_slices_on_text_in_production_code`
3. `serve_is_loopback_read_only::the_state_route_serves_the_same_rows_as_the_grid_and_nothing_else`
4. `serve_is_loopback_read_only::declared_action_reaches_the_agent_and_honours_its_reply`

请**分开处理**，不要把它们算进本次 UI 变更的完成/失败：

- 先写清楚它们为何红（例如旧断言与实际 JSON shape 不一致 / serve.rs 内嵌 JS 的 `.slice`
  被误扫 / 基线计数 3>2）。在结果里纠正原报告的“只有一条”说法。
- 能安全修且不改产品行为/契约的，分开 commit 修；不能安全修的，给出最小建议与证据，不硬改。
- **不要**把 all-features 未绿写成 UI 通过全绿；lead 已记录 20 分钟 `--no-fail-fast` 超时（exit 124）。

## 明确不做

- 不做真 stop/cancel（Anaphase 无 action）；不做真 fork/rewind / 重新生成并替换。
- `steer_message` 仍不回到 UI；除非另有明确设计/人类确认。
- 不改 D-003 的 0.5/1px 宽度，不宣称合规；不改 `--wb-*` 值/候选状态。
- 不改 README.zh-CN.md（lead 刚恢复）、不重建 AGENTS.md、不动 live stack/DB。
- 不加 Liquid Glass/模糊/常驻发光；不删任何既有测试削弱基线。

## 返回格式（写进 `docs/reviews/db-agent-ui-result-2-2026-12-22.md`）

- commit hash（R1、R2、R3、R4 分开更好）
- 改的文件 + 一段说明
- 每条 R 的完成/未完成+b blocker
- 原样测试命令/输出（包括未绿的）
- 截图/证据路径（1440 或 1680，不要只文字）
- 未验证/风险清单
- 完成后由 lead 做最终 review + live 复验。**不要重启 live，不要碰用户窗口。**
