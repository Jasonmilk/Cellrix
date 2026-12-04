# Cellrix 开发导航牌（PLAN）

> **版本**：v1.4
> **日期**：2026-09-17
> **所属方法论**：phyt-DNA v1.0
> **性质**：本文件是 Cellrix 的当前生长阶段导航牌。只含当前阶段 + 下一阶段预览 + 阶段总览。已完成的详细内容移入 GROWTH.md。
> **引用约定**：不带仓名的 `ADR-XXXX` 一律指 `Cellrix:ADR-XXXX`（编号与他仓撞车，跨仓引用必带仓名）。

---

> **现量提醒（2026-12-04，append-only 追加，不改下面任何一行）**
> 本卡是 **2026-09-17** 的快照。下面 T1b–T5 的目标都指向 `web/` 目录，而当前树里
> **`git ls-files web` = 0 命中**（`web-ui/` 只有 2 个无构建入口的组件文件）⇒ 这些条目
> **不能按现行树判读进度**。实际推进在哪，以代码与判据为准（如 `docs/hash-domain.md` 的域表、
> `tools/p0a_domain_check.js` 的门、`ui/` 的选择与渲染判据）。

## 当前阶段：**Web 面板的协议投影（ADR-0021）**

**根因（可证，非推测）**：Cellrix 协议早已定义 `GridDefinition` / `GridSlot`
（`protocol/src/manifest.rs:36-59`）、`SemanticNode.slot_binding`（`snapshot.rs:38`）、
`NodeType::Unknown`（`snapshot.rs:45-54`）。使用者实测为 `protocol`（定义）/ `layout`（纯数学引擎）/
`mock-agent`（夹具），而 **`web/src` 零使用**。

TUI 走「协议网格 → 布局引擎 → `ui`」即**碳硅同构**（DNA 原则 3：人类看到的视觉布局 =
AI 看到的语义拓扑图，不允许"人类可见但 AI 不可寻址"的元素）；**`cellrix-web` 整体绕开协议模型**。
**这才是"界面凭凑式"的根因**——不是"缺一套 slot 系统"。

| 期 | 目标 | 状态 |
|---|---|---|
| **T0** | 槽位契约（`docs/spec/grids.md` v2） | ✅ 已交付 |
| **T1a** | 装配数据化：23 次 `replace` → `web/assets/boot.json` 起搏图 + `web/src/boot.rs`；**不碰 `base.html`** | ✅ **已完成并三重验证** |
| **T1b** | 23 洞收敛为单一洞；**投影协议槽位**（`GridSlot.id` ↔ `slot_binding`） | ⬜ 待人类几何工作落地 |
| **T2** | 皮片自注册 + 装配期校验 V1–V9 | ⬜ |
| **T3** | 静照单向流（承接 `ADR-0018` D5） | ⬜ |
| **T4** | 独立失败边界（一槽崩溃只黑一槽） | ⬜ |
| **T5** | 依赖图分层门（防"凭凑"复发，CI 门禁） | ⬜ |

### 同期完成：三处面板缺陷修复（2026-09-17）

| 缺陷 | 根因 | 状态 |
|---|---|---|
FlowModus 未启用 | 它在跑且健康，但**一键路径拿不到 URL**：`flowmodus_url` 无默认、`up` 只在显式传 flag 时才传（`start-panel.sh` 传了）⇒ 测试面板有数据、人用的那个恒空；且它连"生态点亮"里都没有 | ✅ 修（协议默认 + `up` 按依赖序启停并始终接线 + 探针补条目） |
新经历被并入旧经历 | ① `chainJobIds` 从根**广度优先走整棵子树**（实测三棵根各含 10 段子树、两父各 2 子）② `sendChat` **无条件采纳回复的 job_id** | ✅ 修（窗口改**血缘路径** + 链只在**显式续接**时延续） |
顺序错乱（人类报告） | **周期身份不唯一**：`job_id` 由输入派生 ⇒ 重问同 id ⇒ `anaphase` 的 `session_events` `truncate` 覆写 ⇒ 别的周期仍以被覆写的 id 为父（父比子晚 11 小时） | 🔶 根因定位完成；**`anaphase:ADR-0041`（Proposed）待批** |

**下一阶段预览**：`anaphase:ADR-0041` 批准并落地后复核链顺序；另议 8 份历史多组事件文件
（09-07~09-13）的消费侧投影。

**T1a 判据（三重，全部通过）**

1. 差分测试 `boot_output_is_byte_identical_to_the_legacy_mechanism`（旧序列即预言机，
   非冻结金标——金标会把测试绑到资产**内容**而非装配**机制**）
2. HTTP 层：新二进制页面 vs 改动前**逐字节相同**（244858 B）
3. `verify_live.py` 59/0 · `coupling_audit.py` 0 unresolved · JS 回归网 8/8

红线：`main.rs` 279 行 / `boot.rs` 338 行（均 ≤400）。

**已捕获的陷阱**：`script.html` 内含 `__REFRESH__` ⇒ 派生值必须在宿主皮片展开**之后**
对整体应用一次（链式替换语义承重）；单遍模板替换会把字面量留在页面上。已由
`boot::tests::derived_applies_after_its_host_piece` 守卫。

**诚实约束**：`include_str!` 需字符串字面量 ⇒ 嵌入清单必然留在 `boot.rs`（Rust）。
**图管装配顺序与映射，清单管嵌入内容**；新增资产 = 1 行清单 + 1 条图项。

---

## 下一阶段预览

- **T1b 前置**：`web/tests/layout_test.js:127-129` 的 4a 几何断言（原文
  "Written BEFORE the layout work, so they must be **RED** now"）须先转绿——
  人类几何改动目前在飞（`base.html` / `prove_track.css` 未提交）。
- **T1b 待裁决**：投影深度——只做槽位名对应，还是同时接通 `view_hash.slot_bindings`，
  使 Web 面板与 TUI 共享 `CAPABILITY-13` PC-2 的共识锚点（"所见即所签"）。
- **T5 之外**：E 区缺口（`session-query` 检索 / 崩溃修复 / 子 agent / 沙箱）是否另立 ADR。

**历史候选（均已完成，明细见 GROWTH 与 `docs/archive/growth/`）**：
`ADR-0015` 水之波光 WebUI · `ADR-0016` 证轨资产解耦（400 行红线清零）·
`ADR-0018` 事件族装配层（T0/T1/T2/T3/T4/T6/T7 完成；**T5 阻塞待裁决**——
实时 SSE 是 token 增量非事件族）· 候选 G Anaphase 驾驶舱（`ADR-0009`/`ADR-0010`）。

**候选 G 遗留（活项，非历史）**：transport 两套字节序未统一（物理事实保留，重构项）；
transport 真实集成测试未自动化（手动 pty 实测覆盖）。

---

## 阶段总览

| 阶段 | 内容 | 状态 |
|---|---|---|
| **P0** | 方法论初始化 + 现有代码审查 | ✅ 已完成 |
| **P1** | CI-144 v2.0 对齐（PFP+SAP） | ✅ 已完成 |
| **P2** | Tuck 对接（审计日志 + 安全事件展示） | ✅ 已完成 |
| **P3** | Helix-Mind 联调（语义快照 + 认知工艺展示） | ✅ 已完成 |
| **P4** | Anaphase 联调（编排状态展示 + HITL 交互） | ✅ 已完成 |
| **P5** | Tentacle 联调（工具执行状态 + 插件审计展示） | ✅ 已完成 |
| **P6** | 生产就绪（配置/日志/监控/部署） | ✅ 已完成 |
| **候选 G** | Anaphase 驾驶舱（协议/渲染/live，`ADR-0009`/`ADR-0010`） | ✅ 已完成 |
| **WebUI 资产化** | `ADR-0015` + `ADR-0016`（`web/assets/` 全部 ≤400 行） | ✅ 已完成 |
| **事件族装配层** | `ADR-0018`（T5 待裁决 / T7 已完成） | 🔶 部分 |
| **协议投影** | **`ADR-0021`（本阶段：T0 ✅ / T1a ✅ / T1b–T5 ⬜）** | 🚧 进行中 |

**测试数**：341（2026-09-14 全量实测）；全生态 1563（口径见 `ECOSYSTEM.md` §1）。
**口径陷阱**：`cargo test` 默认 fail-fast，不带 `--no-fail-fast` 不是真实总数。

---

## 方法论检查清单

| 组件 | 状态 | 路径 |
|---|---|---|
| VISION.md | ✅ | `docs/VISION.md` |
| DNA.md | ✅ | `docs/DNA.md` |
| RNA.md | ✅ | `docs/RNA.md` |
| SPEC.md | ✅ | `docs/SPEC.md` |
| spec/philosophy.md | ✅ | `docs/spec/philosophy.md` |
| spec/architecture.md | ✅ | `docs/spec/architecture.md` |
| spec/contract.md | ✅ | `docs/spec/contract.md` |
| spec/safety.md | ✅ | `docs/spec/safety.md` |
| spec/positioning.md | ✅ | `docs/spec/positioning.md` |
| **spec/grids.md** | ✅ **新增（ADR-0021 T0）** | `docs/spec/grids.md` |
| PLAN.md | ✅ | `docs/PLAN.md` |
| GROWTH.md | ✅ | `docs/GROWTH.md` |
| DEPRECATE.md | ✅ | `docs/DEPRECATE.md` |
| decisions/ | ✅ | `docs/decisions/` |
| archive/ | ✅ | `docs/archive/` |

---

*《Cellrix 开发导航牌》v1.4（协议投影 T0/T1a + 三处面板缺陷修复，2026-09-17）。*

---

## 待办场景（append-only 追加，2026-12-04）

> 本节记**场景**，不记日期、不排期、不判通过。条目来自真实使用方（人要能离开电脑也能批），
> 不是「还缺什么」的清单。

### S1 · 异步审批（鉴权 / 有效期 / 手机或社交账号批复 / 事后入事件流）

**为什么记它**：现在的确认闭环是**同步**的 —— 键 → 主循环 → 三态 → 状态栏当帧回音，整条锁在
一个进程、一个终端、一个时间里。要支持「人不在电脑前批准」，触发源就搬到外部设备与外部时间。

**结构上不能怎么做**：把外部动作当成「有人按了个键」塞回 `key_rx`。那会同时撞三件已落的事：
未获重新确认的 pending intent 不得因重放自动执行（`VISION:183`）；三条事件流不混
（模式 / 意图 / 审计）；`intent/applied` 是唯一写入口且带三态与幂等。
⇒ 外部动作只能走 **入口 → 鉴权 → 事件流 → 幂等三态**，不能直接变成视图状态。

**「有效期」是两张纸（一物一名，别混）**：
| 纸 | 跟谁走 | 可否重放 | 属哪层 |
|---|---|---|---|
| 意图的时间窗（这个意图在什么时间窗内有效） | 跟意图走、进事件流、可存档 | 能 | 事实层 |
| 审批链接 / 会话的 TTL | 跟凭据与传输走 | 不能 | 入口层 |

**协议能力现状（三列只读读数，2026-12-04）**：
| 列 | 读数 |
|---|---|
| 在哪定义 | `docs/VISION.md:245` 与 `docs/Cellrix-里程碑与验收标准-对比V12.md:20`：「CI-144 意图格式 `Ci144Intent` 待 M5 适配器 ADR 接入，**未进代码**」 |
| 是否进代码 | `grep -rn 'Ci144Intent' --include=*.rs` ⇒ **0**；协议里只有 `PhysicalIntent` / `ImageIntent`，**无时间窗字段** |
| 谁消费 | **0**（无定义 ⇒ 无消费方） |

⇒ **能力是目标态，不是现量**；本节不得被读成「CI-144 已经能表达时间约束」。

**开工前置（全部未满足）**：P1 八场景（崩溃恢复 / 多客户端 / 断线重连 / 权限位 / 协议版本 /
背压 / 会话删除 / hash 域一致）· 对外入口使 HTTP 监听面 0→1 逐条登记 · 静态单页那条裁定需重开。
