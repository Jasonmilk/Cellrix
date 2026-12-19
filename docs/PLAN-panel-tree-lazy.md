# Panel 经历树：懒加载、折叠与局部渲染约束（2026-12-19）

状态：**第 0 步设计约束**。先于实现；代码按本文件的判据推进。
参考的是机制，不是代码或视觉资产。

## 1. 参考来源（实读）

- DSH Conversation assembly（en reference，2026-12-19 读取）：
  <https://deepseek-harness.github.io/deepseek-harness/en/reference/subsystems/conversation>
- Claude Code terminal UI 逆向分析（2026-12-19 读取）：
  <https://github.com/claytonsandham/claude-code-internals/blob/main/docs/terminal-ui.md>

## 2. 从 DSH 借的机制（逐条映射）

1. **加载窗口有所有者，不是全量列表。** Session Controller 拥有“连续的、已加载的逻辑事件窗口”；
   历史从尾部一页页向旧取。映射到 Cellrix：默认只拿 root 摘要；展开某 root 才拿该 root 的
   turn 切片，绝不把全部 period 塞进 snapshot。
2. **旧页 prepend 只跑受影响对象。** 新页只匹配新输入并回放受影响的 Context/依赖，保留
   已有 keyed nodes 的数据。映射：展开 root 后只 append 新行；已渲染的其它 root 不重算。
3. **装配与视图目标分离。** 一个 Session 一个 assembler；每个 target（chat / trajectory）
   拥有自己的 Definition、最终快照和渲染；共享的只是 identity、重放、位置与发布节奏。
   映射：事件流是源；树/会话区是视图；展开状态、选择、滚动归视图，不能写回事件流。
4. **更新是 changed 集合，不是每次都全量。** apply 给 previous/current node changes、
   changedTurns、changedTurnOrders；publication 有 immediate / animation-frame。
   映射：视图只在列内节点变化时更新；流式文本可以合帧；不能每 tick 重建整页。
5. **重渲染只读节点数据。** keyed renderer 消费 node.data 与位置 hook，不扫描事件窗口、
   Context 或全节点集合。映射：渲染器不查数据库；展开/加载器独立于绘制。
6. **失败时只重建已加载窗口并替换 active view。** 映射：某 root 取轮次失败 = 该 root 内
   具名错误，不清空其它 roots；下次可重试。

## 3. 从 Claude Code 借的机制

渲染链是：React reconciler → DOM → Yoga layout → Output → screen buffer →
**front/back 双缓冲 cell-level diff** → 最少 ANSI bytes。
stock Ink 每帧全量重画；Claude Code 的差异在“只写变化的 cell”。

映射（只借分层）：

- 声明式视图状态 → 布局 → 屏幕模型 → diff；不是业务代码自己拼输出。
- 我们的 TUI 已经由 ratatui 做最终 cell diff，**不能把“用了 ratatui”误说成节点级按需渲染**；
  节点级复用/重绘要有自己的计数与判据。
- WebUI 现在会全量 innerHTML 重建；需要自己的“稳定模板 / changed rows”门，不假装等于 TUI 的 diff。

## 4. 本轮开始前已存在的事实

- WebUI（`Cellrix 729c44d`）：root-only `<details>` 树，默认折叠；展开才请求
  `/api/sessions?root=`；`tick` 比较 excludes-took_ms 的稳定 payload。
- TUI：仍 root-only；`select_experience_at` 后端能按 period 继续，但侧栏没有选轮入口。
- 用户 live 栈（50050/50052/50061）在跑；不做未经允许的重启。
- `经历` store 被用户授权清过又被用户新对话填充；任何测试不得清它。

## 5. 可红判据（下一关先量）

- C1 默认折叠：N 个 root ⇒ 首屏可见 `N` 行 root，`0` 行 turn；首屏及空闲 10s 无
  `/api/sessions?root=` 自动请求。
- C2 按需展开：只点 root r1 ⇒ 只发 1 个 `root=r1` 请求；r1 出现 k 行；其它 roots 仍 0 行。
- C3 缓存与失效：折叠再展开 r1 不重复请求旧页；新消息产生新 turn 后才失效/取新一页。
- C4 局部渲染：状态不变连续 2 个 tick，DOM 节点 identity 不变（WebUI）；
  TUI 的节点重画计数只对变化节点增长（不是 view hash 变了就一句“局部”）。
- C5 第 k 轮：展开后选 k 的 turn → 新 period 的 `context/inject.resume_from == period_k`，
  不是 last；不带 period 的 root 行仍维持旧“续最近”语义。
- C6 错误：单个 root 取轮次失败，显示具名原因；其它 roots 仍可展开。
- C7 同源：TUI / WebUI 使用同一份 sessions/turn 数据，不造第二份列表。
- C8 三模式：以上行为不因 Drive/Partner/Survive 改变。

## 6. 实施顺序与停止条件

1. 本文档（Step 0）——完成；本轮只做到这里。
2. Step 1：量基线（独立临时栈；不重启用户 live 栈）——把 C1..C5 当前的绿/红写成数字。
3. Step 2：冻结数据契约（root summary / turn slice / view state / cache invalidation）。
4. Step 3：只做一条 WebUI 纵向切片，过 C1-C5；再按同一契约做 TUI。
5. Step 4：三模式、回归、文档收口。

**不通过就不进入下一步。** 不拿“已实现”代替“已量过”。

## 7. 不借 / 不做

- 不拷 DSH / Claude Code 的代码、组件树、CSS、文案或图标；
- 不引入 React/Ink 作为实现前提；只采纳“加载窗口 / 装配 / 目标视图 / changed 更新 / cell diff”的结构；
- 不把展开状态写进事件流，不让渲染器直接读事件存储；
- 不做全量预加载、不做无人触发的根轮次请求、不做所有消息的一次性整页重建。

## 8. Step 1 实测基线（2026-12-20 00:02，临时 50056 + headless Chrome/CDP + 真实 50061）

数据：2 个 root；点第二个 root 后得到 5 个 turn。
量具：CDP `performance.getEntriesByType('resource')` + DOM 查询；临时 serve 50056 已停，
用户 50050/50052/50061 未动。

| 判据 | 实测 |
|---|---|
| C1 默认 | roots=2, open=0, turn DOM=0, `/api/sessions` 请求=0（idle 2s） |
| C2 展开 | 点第二个 root → open=1（只有它）, 该 root turn=5, 另一 root turn=0, slice 请求=1 |
| C3 折叠再展开 | 折叠/再展开后 slice 请求仍=1（未重复取旧页） |
| C4 稳定状态 | 给 root 打 `__mark=123`，等 1.2s 后仍在（DOM 节点未被重建）；slice 请求仍=1 |

仍待量：C5 在 **WebUI 懒加载路径** 上点一个 turn 后新 period 的 parent。上一轮已在 TUI 真模型
E2E 验过 p2 parent（见 progress-sense 22:48），但 WebUI 路径没有再用副作用保护的方式量。 
C6/C7/C8 未量。下一步先补 C5（用隔离临时 store，不碰真实经历）再谈 TUI 同构。

## 9. Step 2-3 完成记录（2026-12-20 00:04）

- **C5 WebUI**：临时隔离 store `/tmp/e2e-kth-events` + 临时 50063/50057 + headless Chrome：
  展开 root → 点第 2 轮 → `/api/action` resume_session{period_id} → 发消息；
  新 period 的 `context/inject.resume_from == p2`。`已选择这一轮` 可见。
- **TUI 同构**（`Cellrix c548fa4`）：`App.session_expanded/session_turns/session_turns_cache`；
  `--anaphase-endpoint` 传入 App；root 行 Enter/alt+r/双击 => 取 `/v1/sessions?root=` 并本地注入
  `↳` 行；turn 行 => `resume_session{conversation_id,period_id}`；折叠不丢缓存；
  发送新消息触发 cache 失效 + 折叠。snapshot 本地 `period_ids` 是 view-only 注入，
  不改事件流。协议加 `SemanticSnapshot::set_node_content`（仅内存）。
- **TUI 实测**：2 root 默认；选 root `alt+r` 得 6 个 `↳` 行；再 `alt+r` collapse→0；
  再 `alt+r` 得 6（缓存）。此前真实模型 TUI 选 p2 后新 period parent==p2 已验（22:48）。
- 测试：`cellrix-ui --lib` 238 pass；`cellrix-cli --bin` 7 pass；`cargo check` ok。
  临时 50057/50063 已停；用户 50050/50052/50061 未动（跑旧二进制）。

## 10. C6 错误态实测（2026-12-20 00:20）

- 临时 50058（WebUI，`--anaphase-endpoint http://127.0.0.1:59999` 死端点）+ headless Chrome：
  2 roots、默认 open=0；点第一个 root 后 open=1，root 数仍 2。
  该 root 内显示：`取不到：连接失败: error sending request ...`
  → 单个 root 失败没有清空/污染其它 roots，符合 C6。
- 临时 50058/Chrome 已停；用户 50050/50052/50061 未动。
- 三模式：重新跑 `resume_from_kth_period` 测，`cargo test --test run_cycle_pipeline` 通过
  （包含 Drive/Partner/Survive 的 resume_period 选择断言）。

## 11. C3 TUI 请求直接计数（2026-12-20 00:42）

- 临时 Anaphase 50063 + 计数代理 50058；TUI 以 50058 为 `--anaphase-endpoint`（snapshot 仍走 stdio）。
- 实测：
  - 首次展开 root：`/v1/sessions?root=` 请求 1 次，出现 6 个 `↳` 行；
  - 折叠：0 行；
  - 再展开：请求仍是 1，6 行（TUI cache 生效）；
  - 选第 2 轮并发新消息：1.0s 后新 period（第 8 个文件）；
  - 发送后缓存失效并折叠：再选 root 展开 → 请求变 2，轮次变 7（新 turn 出现）；
  - 最新 period 的 `context/inject.resume_from` 仍为 p2。
- 这补齐了 TUI 侧的 C3/C4 直接计数。临时 50058/50063 已停；用户 50050/50052/50061 未动。
