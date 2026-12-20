# WebUI 主题皮肤推导 · Lumtact 候选 (2026-12-20)

状态：**candidate / implemented**。不是 taste active，不代人类签署；下一次人类评审可推翻。
先读过 `lumtract/VISION.md`、`lumtract/web-viewer/src/design/lumtact-tokens.css`、
`lumtract/web-viewer/public/docs/engineering-guide/interaction/feedback-and-states.md`，
并在 Lumtract 跑了 `npm run brief`（4R 入口）。

## 1. 目的 [PURPOSE]

Cellrix 是 **长会话 + 可视证轨** 工作台。主题的目的不是"更好看"，而是：

1. 阅读 Helix 答复与证轨 30 分钟不累；
2. 一眼分清正文、思考、工具、记忆；记忆继续区分本经历 / 本经历外 / 来源未知；
3. 状态变化可见，但装饰不抢正文；
4. 键盘、触屏、弱动效环境都可用；
5. 每个颜色值有语义、可测量、可复核，不靠目测。

## 2. 继承与不继承（Lumtract 4R）

- **继承**：`sp 4/8/12/16/24` 网格、`radius sm4/md8/lg12`、`hit.min=44`、`dur press120/state200/enter260/breath1400` 与 P-001/P-010/P-019/R-005 的硬边界。
- **不继承为本质**： Lumtract 的默认深色、水蓝、微光、波纹只是 [GENE] 候选，不是 Lumtact 方法本身。
- **重选的 [GENE]**： Cellrix 的内容是长文 + 证据；默认 **auto，跟随系统**，不是强制 dark（D-006：dark 不是更高级，只是特定环境解）。

## 3. 裁决顺序（L0 → L1 → L2 → L3）

- **L0 生存/可达性**：文字对比度实测 ≥4.5:1；交互热区 ≥44px；focus-visible 2px 外环；闪烁 ≤3Hz 且 reduced-motion 停；界面状态不只靠颜色。
- **L1 识读权**：正文 > 元数据 > hint 的层级单调；语义色只做语义；hover 不是必需入口。
- **L2 平台惯例**：`auto/light/dark` 三段式、Esc 关抽屉、点击 chip 聚焦原节点。
- **L3 品味**：品牌蓝、圆角、可选波纹最后决定；不新增常驻 glow / 背景渐变 / 玻璃拟态。
- 冲突：对比度 > 统一品牌色；可用性 > 美观；正文 > 装饰。

## 4. 颜色决策与来源

- 深色沿用 Lumtract token 的中性底：`bg #1A1A1A` / `surface #1F1F1F` / `elevated #262626`；`fg #EDEDED`；`text-2 #A8A8A8`；`line #2E2E2E` / strong `#3D3D3D`。
- 浅色沿用 Lumtract light：`#FFFFFF` / `#FAFAFA` / `#F2F2F2`；fg `#1A1A1A`；text2 `#5A5A5A`；line `#E2E2E2` / strong `#CFCFCF`。
- `--brand` 保持 Lumtract `#2B8CBE`；主按钮前景 `--brand-on #06131A` → **5.02:1**（不是白字 3.75:1）。
- 品牌文字另用两档满足正文：dark `#6DB7D9`、light `#1D6F98`，避免把"填充品牌色"直接当正文色（L-002 仍需语义）。
- 语义色直接用 Lumtract 的 `-fg` 档：success `#6DCA7A / #1B5E20`，warn `#E0A83C / #6B4700`，danger `#F08A80 / #8C1D14`；不拿它们当装饰。
- `--violet` 是历史名，现映射到品牌文字色；不再新增无来源的紫色。记忆/工具用文字和位置分型，色相不独自承担语义。
- 表面/边线不用 alpha 叠多层：`--hover/#262626`、`--selected`、`--user`、`--chip-bg` 为不透明候选；`--shadow` 仅在浮层。

实测对比（sRGB 相对亮度，WCAG 公式）：

| 组合 | 比值 |
|---|---:|
| dark text1 on bg/panel | 14.87 / 14.08 |
| dark dim on bg/panel | 7.32 / 6.93 |
| dark brand-ink on bg/panel | 7.81 / 7.40 |
| light text1 on white/panel | 17.40 / 16.67 |
| light dim on white/panel | 6.90 / 6.61 |
| light brand-ink on white/panel | 5.56 / 5.32 |
| brand-on on brand | 5.02 |

（`text3` 的 Lumtract 原值在浅色为 3.31:1；**Cellrix 不用它当正文/元数据**，元数据用 text2。）

## 5. 交互/结构决策

- 主题：`auto | light | dark`；默认 auto，localStorage `cellrix.theme`；head 里同步设 `data-theme` 避免闪白；切换按钮 `#themeBtn` 走 auto→light→dark；系统主题变化在 auto 下即时响应。
- 热区：`--hit-min:44px` 用于 `button`、`summary`、`.turn`、`.tracebtn`；`summary`/行均为 44px 高（P-010）。
- 单一瞬时状态：`data-state = focus | active | hover | default`，优先级 focus > active > hover > default；CSS 中所有 `:hover` 已移除，改为 `[data-state='hover']`；`.memchip` 浮层在 focus 也可显示（hover 不是唯一入口）；`:focus-visible` 仅保留为无 JS 的 outline fallback。
- 几何：加入 `--space-1..5`（4/8/12/16/24）与 `--radius-sm/md/lg`（4/8/12）；padding/margin/gap 的数值声明已替换为 token（余 1px hairline 与 empty-state 44px 例外），border-radius 全部 token 化（999px pill 例外）。
- .turn 有 role=button/tabindex=0，可用 Enter/Space 选轮；有 aria-current；原生 details 提供 aria-expanded；关闭证轨把焦点还给触发元素。
- `prefers-reduced-motion` 禁用 blink/过渡/平滑滚动。
- 大方向保留：证轨仍默认折叠 + 本经历/本经历外/来源未知 + 时间戳 + hover 详情/click 定位。
- 新增 `--shadow` 仅浮层；不引入环境辉光/背景动画；"果从因的位置长出"的波纹是可选 L3，本轮未做。

## 6. 验证

- `cargo check -p cellrix-cli` / `cargo test -p cellrix-cli --bin cellrix-cli`（7 pass）。
- 用 CDP 加载页面：切换按钮存在、data-theme 在 auto/light/dark 能切、色值随主题变化（见测试记录）。
- 所有硬编码 hex 已收成两套 token；只有 token 块里保留 literal。
- **未做**：没有跑 Lumtract 的 verify/build（不同代码库）；没有全量键盘/读屏测试；未做自动化截图基线。

## 7. Debt / 下一步（诚实清单）

1. Lumtract 的 verify/build 未跑（不是同仓的依赖）；未做自动化键盘/读屏测试。
2. padding/margin 中仅余 1px hairline 与 empty-state 的 44px 垂直留白未换成网格 token；无截图基线。
3. 本轮不引入 Lumtract 的波纹物理；避免把 demo 皮肤误当约束或先做装饰。

## 8. CDP 验证（2026-12-20）

- 初始（无 localStorage，系统 light）→ `data-theme=light`, `data-theme-pref=auto`, 按钮 `◐ 自动`；`--bg #fff`, `--fg #1a1a1a`。
- 点击 3 次：auto→light→dark→auto；`data-theme` 分别 light/dark/light，按钮 `◐ 自动 → ☀ 浅色 → ☾ 深色`；对应 bg 读数为 `#fff` / `#1a1a1a`。
- 模拟系统 `prefers-color-scheme: dark` + auto：重载后 data-theme=dark、按钮仍 `◐ 自动`；清除模拟后回 light。localStorage 设置 dark 重载后仍是 dark，再设 auto 回系统值。
- 主题按钮实测高度 44px；reduced-motion 模拟下 `.lcur` computed `animation-name:none`，scroll-behavior auto。
- 空会话提示随发送键变化：默认显示「Ctrl+Enter 发送」。
- 证轨仍能由 showTrace 打开：关键 tags=我最喜欢/数字/多少，5 个 tsec 默认折叠、focus 才展开，无 JS 异常。
- 截图人工查看（1280x820, light/dark）完成；不是截图基线测试。

## 9. 继续完成（同日）

- `data-state` 挂到 button/summary/.turn/.memchip/textarea；pointerover→hover、pointerdown→active、pointerup→回 hover、pointerout→default 已用 Chrome 验证；
  单 attr 保证 focus 与 hover 不叠加；disabled 时回 default（语义属性仍保留）。CSS 中已搜不到 `:hover`。
- 44px：`details.tsec > summary` 实测 44px；全局 summary 与 .turn 使用 `--hit-min`；按钮/主题按钮沿用 44。
- 键盘：`.turn` 获得 role=button、tabindex=0、aria-current，Enter/Space 选择；证轨关闭后 `document.activeElement` 回到触发它的 `#themeBtn`（实测）。
- 间距/圆角：所有 padding/margin/gap 数值已换算到 4/8/12/16/24 token（余 1px hairline 与 empty-state 44px 垂直留白）；border-radius 只剩 999px pill 是字面值。
- 焦点：showTrace 后焦点进关闭按钮；Tab/Shift+Tab 在 dialog 内循环；Esc/关闭后焦点回到触发点。未做自动化键盘/读屏测试。`cargo test -p cellrix-cli --bin cellrix-cli` 7 passed。

## 10. 参考 DSH 0.3.0-rc.4 的对话布局（2026-12-20）

读取了当前安装的 `dsh-client-ui-chat` / `dsh-client-ui-conversation` README 与 `MessageItem.module.css`：

- DSH 的 userRow 是 `align-items:flex-end`，bubble 在右；这是本次“名字 + 输入右对齐”的直接依据。
- DSH 的 main transcript 在 Conversation body 的 64% 宽、680–880px 区间，composer 比 transcript 宽 32px。
- DSH 的 process/reasoning 组各自拥有 local disclosure state，折叠/展开不互相污染（README Turn Process Folding）。

Cellrix 采用：

- **过程块不再是一个总开关**。替代为同一 `.mprocs` 容器下三个独立 `<details class="mproc">`：
  `思考过程` / `工具调用` / `记忆`；它们各自 open 状态互不影响。
  - 记忆摘要仍带 `本经历 / 本经历外 / 来源未知` 计数；
  - 工具与记忆 chip 的 hover/click 逻辑不变。
- 用户气泡整体 `text-align:right`，`.who` 也右对齐；`margin-left:auto` 保留；最大宽度从 86% 收到 `min(70%, 620px)`，参考 DSH 的 userStack 上限但不直接复制比例。
- 内容列：`--chat-col:760px`；`--composer-col:calc(760px + 32px)=792px`（宽度参考 DSH 的“composer 比 transcript 宽 32px”）。在本机 1280 宽下实测：消息列 760、composer 792、无横向溢出。
- 说明：未照搬 DSH 的 64% 动态比例与 680–880 区间，采用固定 760 的稳定阅读列；小屏媒体查询仍按原样 100% 收缩。

验证（Chrome/CDP）：

- 合成过程数据：3 个 `.mproc`；点开第一个后 `open=[true,false,false]`，标题为
  `思考过程 5 字 / 工具调用 1 / 记忆 1 片`；
- 证轨的 `tsec` 点开“思考过程”后：`[true,false,false,false,false]`，记忆检索没有跟着打开；
- 用户消息：`text-align:right`、`.who` 同值；bubble 右边 1160 = messages 列右边 1160；bubble 宽 532；
- `.msg` 宽 760、composer 宽 792、`scrollWidth-innerWidth` = 0。
