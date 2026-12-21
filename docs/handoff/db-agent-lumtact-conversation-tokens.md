# 给 db-agent：Lumtact 对话工作台语义层（可直接复制）

**本体先对齐：Lumtact（水之波光）是灵魂、设计理念与品味本体；Lumtract 是推导、校验、
审计的辅助工具。** 下面 `lumtract/...` 只是工具与规则所在的仓库路径，不表示把它当作设计师。

请以 **Lumtact 设计体系**的方法，为“长时间对话 + 证据查看”补一层
**语义 token 与 usage contract**。这一步只产 token/spec，不改 Cellrix 的布局实现，不改 DSH，
不重做品牌、不换默认深浅、不把水蓝/微光/暗色审美写成公理。

## 参考边界（2026-12-22 人类补充）

- 先查 Lumtact 已覆盖的约束/指南；覆盖到的直接服从，**不要另抄一个**。
- 仅在 Lumtact 没有覆盖的对话工作台域，才把 DSH Claude-style（结构/安静行/状态机）和
  元宝 WebChat（全高左栏、整块 composer、人话过程摘要）作为参考案例。
- 借鉴必须写 **来源 / 差异 / 缺口**；外部参考只可作 `[ENG]` 平台惯例证据，不能冒充
  `[PHYS]` 钻石；**不得照搬它们的配色、字体、圆角/间距数值**，这些必须按 Lumtact 重新推导。
- Lumtact 已有 `feedback-and-states.md §IX-07` 的标签四型（静态/可切换/动作跳转/可移除）。
  本轮只补这些语义的**视觉角色/token**（link / chip / hashtag / inline code / highlight /
  status）；不能改变四型的 HTML/ARIA 与点击边界，不能把静态标签做成可点击。
- 现有覆盖必须先沿用：状态 `data-state` 单瞬时态、busy/error 持久语义、悬停四档、44px 热区、
  focus 可见、reduced-motion、渐进披露、显著性预算。

## 先读（别凭记忆）

- `/Users/jason/Developer/Jasonmilk/lumtract/VISION.md`
- `/Users/jason/Developer/Jasonmilk/lumtract/web-viewer/src/design/lumtact-tokens.css`
- `/Users/jason/Developer/Jasonmilk/lumtract/web-viewer/src/design/tokens.ts`（若存在）
- `/Users/jason/Developer/Jasonmilk/lumtract/web-viewer/public/docs/adrs/ADR-0006-luminous-semantics-constraint.md`
- `/Users/jason/Developer/Jasonmilk/lumtract/web-viewer/public/docs/engineering-guide/interaction/feedback-and-states.md`
- Cellrix 的消费现状（只做来源，不是让你改它）：
  `/Users/jason/Developer/Jasonmilk/Cellrix/cli/src/serve.rs` 的 `:root` / `[data-theme="dark"]` 两套
  候选变量，以及 `/Users/jason/Developer/Jasonmilk/Cellrix/docs/PLAN-webui-theme.md`。
- 形态参考（读结构和层级，不照搬颜色）：DSH 的
  `dsh-client-ui-chat/src/client/chat/{ContextInjectionRow,DisclosureRow,ReasoningRow,TurnProcessNodeView}.module.css`；
  用户给的 `dsh-claude-style`。

## 现状问题（要解决的，不是重设计）

Cellrix 现在的 `--bg/--panel/--dim/--blue/--chip-bg/--code-bg/...` 是“颜色别名”，不是语义层：
同一个 `--blue` 同时当品牌字、链接、可点击标记；状态、标签、主题、行内代码混在一起，无法
稳定回答“这个应该可点吗？该是 chip 还是 #标签？”。当前 Lumtact v10.0.2-alpha 有
base/surface、text-1/2/3、brand、success/warn/danger、row-state、radius/spacing/hit/motion，
但**没有对话工作台专用的语义角色层**。请补这一层，并给 Cellrix 的旧别名一张迁移映射表。

## 必须定义的语义与边界

1. **link（链接）**：只给外部 URL、来源、可导航到另一轮/节点的真实目的地；`<a>` 或 button 语义，
   hover/focus 可见下划线/底色，键盘可达。不得用 accent 给静态强调或静态 label。
2. **tag/chip（标签）**：给实体/状态/验证层级，例如 `L2`、`L3`、`Citable`、`Crystal`、
   `candidate`、`green`、`v1`、`s1`、`budget-dropped`。小号、扁平、细边/浅底，非交互时
   无手型无 hover 变化。必须能与链接区分。
3. **hashtag（#标签/深底色）**：给主题类别，例如 `#热力学`、`#L2知识库`、主题卡分类、记忆主题。
   深底色块，可点击时才是交互；与 tag 的形状/底色层级不同。不能只靠颜色深浅区分（需说明
   背景 token、边框、可能的槽位/标签前缀）。
4. **inline code / code block**：`c1`、`target`、`verify_derivation`、formula、slot id、字段名。
   mono + code surface，不当链接；与 `tag` 不混。
5. **highlight**：仅用于搜索命中、当前引用目标、定位节点；背景 tint/marker，可取消；不是一般“重点句”。
6. **status / semantic**：success/warn/danger、运行中、失败、可重试；成对的 fg/bg/on-fill，
   不只靠颜色（icon/text/形态辅助）。不能拿 brand accent 当 success。
7. **selection/focus**：文本选择、当前选中轮次、focus-visible 外环要分开；不要混用 `--selected`。
8. **层级与形态 token**（按需要，不是强造）：
   - surface：canvas / sidebar / input-card / context-body / code-block / overlay / user-bubble；
   - ink：primary / secondary / tertiary / caption / placeholder / disabled；
   - hairline（0.5px 内容分隔）、1px 结构边、focus ring；
   - 对话特有的：process row 33、reasoning/tool disclosure 24、context body max 141、left indent 22、
     composer 14 行上限、sidebar 280、chat 760、composer ~792、hit-min 44（复用现有，不要另造一份）；
   - hover/selected/active 只从现有 row-state 扩展，不叠 alpha 多套。
   如果按 Lumtact 的方法这些长度应属 feature-local，请在文档里说清楚“为何不升 token”，
   不要强行把所有像素都变全局 token。

## 约束（硬）

- 遵守 VISION 的 4R/证据等级与“目的→约束→冲突裁决→值”的来源标注；不把 GENE 皮肤当方法本质。
- Lumtract 是推导/校验/审计工具，**不是品味权威**；不得让工具代替或自批人类裁决。
- 不修改 `VISION.md`、不改 DNA 原句、不自行授权改 `--brand`/默认主题；只能提议。
- 不引入新色相来“好看”；需要新值时先说明缺的是哪个语义、为何现有不表达、冲突裁决与对比度。
- 对比度不能只凭眼：正文文字 ≥ 4.5:1；非文字控件/边界以现有体系要求为准；accent 的使用面积
  继续受克制约束（约 <10% visible chrome 的参考，来自 dsh-claude-style；如不采用请说明）。
- 所有可点击对象：hover、focus-visible、键盘可达、不要颜色单独承载语义。
- 不修改 Cellrix；不重命名现有 Lumtact token（要加 alias 或新增角色层）。
- 文档不要复制会腐的计数；引用文件/路径。

## 交付（请按这个顺序返回）

1. **语义角色清单表**：role 名 → 建议 token 名 → light / dark 值 → 用于 → 明确不用于
   → 对比度实测（公式/工具）→ 来源与约束/裁决。至少覆盖 link、link-hover、tag、hashtag、
   inline-code、code-block、highlight、focus、success/warn/danger、辅助三档 ink、canvas/sidebar/
   composer/context/code surfaces。
2. **Lumtact token 改动**：在 `lumtact-tokens.css` 增加声明的 diff（root + light），必要时同步
   `tokens.ts`（保持每个值的 source/constraints/why/hardness 结构，如已有）。
3. **Cellrix 迁移对照表**：当前 `--bg/--panel/--panel2/--line/--dim/--blue/--violet/--green/
   --red/--amber/--hover/--selected/--user/--chip-bg/--chip-border/--code-bg/...`
   各映射到哪个新 role；哪些废弃，哪些保留 alias，冲突点是什么。不要直接改 Cellrix。
4. **usage examples**（5–8 条 short rules）：
   “什么时候用 link 不用 tag”、“为什么 claim_id 是 inline code 不是 tag”、“#热力学 什么时候
   是 hashtag 不是 tag”、“green 候选是 chip 不是 success 绿”、“什么高亮、什么只加粗”。
5. **验证**：运行 Lumtract 的现成检查/测试（先读命令，再真实跑；不能跑就说明）；报告 exact
   command 与结果，别写未跑的绿；如发现无法验证的对比度或状态，标 `unverified`。
6. **未决/需人类签署**：色彩/用法候选若越出既有约束，列提案，不擅自定为 taste active。

## 返回格式（short）

- 可粘贴的 token diff 路径/摘要
- “used for / never used for” 角色表
- 迁移对照
- 验证命令与结果
- 未决 3 条以内

先不要改 UI。把这份反馈给 lead 后，由 lead 再决定是否接入 Cellrix。
