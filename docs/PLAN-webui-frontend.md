# WebUI 前端：可读、可操作（2026-12-20）

状态：设计约束 + 已落地首版（`Cellrix 8e62d02`）。只借结构，不抄代码/视觉资产。

## 借鉴（实读）

- DSH conversation assembly：事件入口 → target-neutral assembly → Chat/Trajectory 各自定义、最终快照与渲染；changed updates；immediate / animation-frame。
- Claude Code terminal UI 分析：React reconciler → DOM → layout → screen buffer → cell diff；单帧只发变化的 cell。
- Codex TUI：
  - `chatwidget.rs`：committed transcript cells + in-flight active cell，流式时原 cell 原地更新；overlay 用 render-only live tail。
  - `bottom_pane/mod.rs`：底部 pane 拥有 composer 与临时 view/modal；任务运行 indicator 是派生 state，独立于消息数据。
  - [tui-patterns Codex 布局](https://github.com/LukasParke/tui-patterns/blob/main/codex-cli/index.md)：transcript cells、状态行（Working + elapsed）、composer、footer hints、overlay 分层。

来源：
[DSH conversation](https://deepseek-harness.github.io/deepseek-harness/en/reference/subsystems/conversation) ·
[Claude Code terminal UI](https://github.com/claytonsandham/claude-code-internals/blob/main/docs/terminal-ui.md) ·
[Codex chatwidget](https://github.com/openai/codex/blob/main/codex-rs/tui/src/chatwidget.rs) ·
[Codex bottom pane](https://github.com/openai/codex/blob/main/codex-rs/tui/src/bottom_pane/mod.rs)

## 映射到 Cellrix WebUI

布局（首屏，无需打开任何 JSON）：

- 顶栏：Cellrix · 状态（阶段 · 模式）· 第 N 步 / 账本 N 条 · 只读+动作桥
- 左栏：经历树（默认 root-only；点 root 才加载该 root 的轮次；点一轮 = 选这一段）
- 中央：对话 transcript，user 与 Helix 各自气泡；没有内容时说下一步怎么做
- transcript 顶部：`工作过程 · N 项`（默认收起）——把白盒节点放这里，不再默认展示 JSON
- composer 下方：`正在工作 · activity`；底部提示 Enter 发送 / Shift+Enter 换行
- 出错：单个 root 内具名错误；连接失败在 note；不清掉既有 transcript

交互：

- 输入 → 发送按钮（发送中 disabled，立即出现本地 echo，不等 agent 回复才在屏上出现用户消息）；
- 成功后清空；失败把草稿放回输入框并说名原因；
- 状态用中文映射常见 phase（感知/推理/执行…）与 mode（协作/直驱/自主，Survive 仍保留）；
- 页面只比较稳定 payload（status/activity/nodes/actions/messages），忽略 `took_ms` 才决定是否重建 DOM。

## 已落地（首版）

`cli/src/serve.rs`：替换旧“所有节点直接 details/JSON”的页面；新的 header/sidebar/transcript/process/composer/footer；
新增 `/api/state.activity`；保留 lazy `/api/sessions?root=` 与 period_id resume。

实测（临时 50063/50057，真实快照）：1280×820 headless screenshot 布局成立；2 roots、默认折叠 0 turn；
点 root 出 7 个 turn；输入 `WEBUI_NEW_OK` 得到新 period 与回复；`/api/state.messages` 中出现 driver+helix 两条；
无 JS `node --check` 错误。`cargo test -p cellrix-cli --bin cellrix-cli`: 7 pass。

## 尚未做

- **流式**：WebUI 仍轮询 /api/state，拿不到 SSE deltas；需把 anaphase `/v1/chat` SSE 接到 WebUI 的 active cell/局部渲染。
- 无 markdown/代码高亮；无工具卡（tool start/end 可折叠卡）；无过期/替换状态；无多轮滚动锚点。
- 动作按钮目前只用 composer 发 send_message；snapshot 的其它 actions 还没做成按钮/表单。
- 三模式 UI 只有文字映射；未做完整矩阵回归；Survive 暂不开发（用户 2026-12-20 指示）。
- 没有用真实用户栈验证新页面（当前 50050/50061 已停；临时在 50057 验）。
