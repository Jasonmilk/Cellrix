# Markdown 渲染（2026-12-20）

状态：先规划；随后实现安全基础版。参考 DSH `ui-primitives` 的 MarkdownText 结构，不复制代码。

## DSH 的做法（实读）

- `MarkdownText` 渲染 **untrusted GFM**（+ TeX math），并屏蔽不安全的链接/图片；HTML 不直接执行。
- 流式时，**增量解析**：除了尾部两个 block 之外全部冻结为缓存的 React elements，只重解析尾部；
  用 source offset 作 block key，React 保持已定稿块的 identity。
- 最后一个未关闭的 fenced code 会保留 code block，仅把最后完成行+当前半行走 GFM；关闭 fence 或歧义时回到普通尾部解析。
- **定稿后做全量 parse**：跨 block 的 reference links、footnotes 等在流式期间可以保持字面，final 才解析。
- 数学（KaTeX）只有 reply settle 后排版；streaming 时 TeX source 先显示为文本。
- 代码高亮也按 block 续算，不每次从头算。

来源：<https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/client/ui-primitives/README.md#streaming-markdown>。

## Cellrix 现状

- WebUI：`renderMessages`/`renderLive` 用 `esc(text)` + CSS `white-space:pre-wrap`；**没有 Markdown**。
- 用户消息也纯文本；思考仍是纯文本（应继续用 plain pre）。
- 已具备流式事件与 rAF 合并（`live.text`），可直接把 live text 交给 Markdown renderer；
  定稿后 `/api/state.messages` 接替 live。

## 计划

### P0 安全
- 所有输入先 escape；只生成自己白名单的标签/属性。
- 链接只允许 http/https；裸 HTML（含 `<script>`, `<img onerror>`）不能变成 DOM；原始 HTML 一律字面。
- 不允许 `javascript:` / data: 链接。

### P1 block + inline
- 块：ATX headings、fenced code（``` …）、ul/ol lists、blockquote、hr、paragraph、hard line break。
- 行内：inline code、**bold**、*italic*、~~del~~、[label](https://...)；
- 表格可先做最小 GFM pipe table；其余（脚注/列表嵌套/任务）之后补。
- code fence 内不解析 Markdown，原样 pre/code；无语言高亮。

### P2 流式接入
- live bubble 的正文用同一个 md renderer，思考仍 plain pre。
- **按 block 缓存**：保留按 source offset 生成的 top-level block HTML；尾部 2 块重解析（DSH 思路）；
  unfinalized fence 按 code block 呈现；final 到达再做全量渲染校正。
- 首次先实现安全正确 + 局部缓存；若 block 缓存不能安全判定则退回全量，不可出现错误吞字。

### P3 集成/验收
- assistant durable 消息使用 md；user 消息保持 plain（DSH 默认也不渲染 user 输入）。
- 撤销/最终回答替换 live 时文本与 md 不重复；复制仍是原文。
- 反样本：`<script>`, `<img onerror>`, `[x](javascript:...)` 不能执行/形成链接；
  code fence 中的 `**` 不粗体；流式未闭合 `**` 不吞字；表格不变成段落。
- `node --check`、Cellrix CLI tests；Chrome CDP 对最终/流式文本检查。

## 非目标（本轮）
- KaTeX 数学（DSH 也是 settle 后排版）、语法高亮、图片灯箱、原始 HTML、复杂脚注。
- 不引入 React/第三方 CDN 依赖（WebUI 保持单页零外网）。

## 已落地（2026-12-20 13:25）

- `Cellrix` WebUI 新增 `mdInline` / `mdBlocks` / `md`：
  - 先 `esc`；只允许自己生成的白名单 tag；链接仅 http/https；
  - 支持 ATX heading、fenced code、ul/ol、blockquote、hr、paragraph、inline code、bold/italic/del、link、pipe table；
  - `mdCache` 对同一文本缓存（max 120），避免重复解析已定稿消息；
  - assistant durable 与 live 都走 md；user 和 thinking 保持 plain pre。
- 安全/效果 CDP：`<script>` / `<img onerror>` 全部字面转义；`javascript:` link 不变成 href；
  代码 spanning `**` 不粗体；heading/fence/strong/inline code 正确。
- 真实 E2E：要求 Markdown 回答（标题/粗体/行内码/列表/python 代码块/2x2 表格），
  最终渲染：h2 1、pre.mdcode 1、table 1、strong 1、inline code 2、list 1。
- 与 DSH 差距：本轮用整段 `mdCache`，没有做 DSH 的“尾部两块再解析/按 source offset 冻结”；没有 KaTeX、
  syntax highlight、图片灯箱、原始 HTML、复杂 reference/footnote。上述均列入后续。
