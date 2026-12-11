# 腐烂找回登记 + 裁决记录（2026-12-11 · append-only）

> **性质：登记令与找回令，不是开工令。** 本件只做两件事：
> ① 把已腐 / 断链逐条**具名**并给取回命令；② 把裁决记为**「未立项意图」**。
> **找回 ≠ 修复 ≠ 删除**：只登记"它写了什么 / 当轮实际是什么"，**不改原行、不在别处重建副本**。
> 依据仓内自述：`README.md:8`「徽章与计数一律不写（会腐）⇒ 要读数就跑命令」；
> `README.md:86-87`「已腐……取回路径 `git show a506aae:README.md`，**不要在本文件重建副本**」。

**当轮锚点**（exact sha，逐轮重取，不沿用旧锚）

```
Cellrix/rs   = c49efc29d7f1d1fc95ed3736e8eda30640dbe006
Cellrix/main = 083c690031e527fd2442d69ce4d63f9426734b79
```

## 一、腐烂找回（10 格，逐条具名）

格式：**坐标 · 它写了什么 · 当轮实际是什么 · 取回命令 / 状态**。

### 5.1 `docs/spec/contract.md`（v1.0 · 2026-08-30 · 133 行）
- **写了什么**：`AgentEvent` 5 类（Snapshot/Action/Heartbeat/Suspend/Resume）；节点 8 类旧名（text_panel/button/input/list/…）；`"view_hash":"sha256:…"`；节点含 `coords`/`interactive`/`metadata`；UDS `/tmp/cellrix.sock` · TCP `8443`。
- **当轮实际**：`AgentEvent` **11 变体**（`PROTOCOL_VERSION=2`）；`NodeType` **另 8 类**（StateTree/TextPanel/ActionButton/ProgressBar/CodeDiff/Metrics/TagStrip/Unknown）；`ViewHash([u8;32])` `#[serde(transparent)]`；`SemanticNode` 6 字段；rs 面 = 0，视觉出口是 `snapshot --html` 静态页。
- **取回 / 状态**：`git show c49efc2:docs/spec/contract.md`，对照 `protocol/src/{agent_event,snapshot,view_hash}.rs`。**已腐 · 待 owner 裁是否追加一节（不重写）**。

### 5.2 `README.md:28` ↔ `README.zh-CN.md:31`
- **写了什么**：英文版「`cellrix-web`/`web/` 已不存在」；中文版仍指 `node web/tests/run_all.js`。
- **当轮实际**：rs 树 `web/` **0 文件**，该脚本不在。
- **状态**：**断链**；中文版只登记、不改（append-only）。

### 5.3 `docs/PLAN.md:11-15`
- **写了什么**：自认 **2026-09-17 快照**，T1b–T5 全指向 `web/`。
- **当轮实际**：`git ls-files web` = 0。
- **状态**：仓内已有"现量提醒"＝**防腐范本**，登记时**引用它，不复制它**。

### 5.4 `docs/PLAN-interactive-surface.md:34` vs `:141/:153/:209/:305`
- **写了什么**：`:34`「`AgentEvent` **4 变体**」、`:153`「Cellrix 4 / vendored 4」。
- **当轮实际**：已追加 7 变体 = **11**；`PROTOCOL_VERSION=2`；K18 绿。
- **状态**：标 **「§4.8 before 历史读数，append-only 不互证」**；取 `:141` 的「2026-12-06 状态更正」。

### 5.5 `docs/hash-domain.md:31-32` / `protocol/src/view_hash.rs:18-20`
- **写了什么**：`epoch_time` / `layout_overrides` 列"债务型排除"，退休日期**未定**；`ViewHashCompute`「由渲染后端实现」。
- **当轮实际**：实现归属未见具名落点。
- **状态**：**待验 / UNMEASURABLE，不是绿**；`tools/p0b_replay_check.js:61` 的 `theme_version:'v0'` 是回放夹具初值，不是当前读数。

### 5.6 旧色板 5 处 + `CONTRIBUTING_AI.md:3`
- **写了什么**：`#5B5FC7 / #18181A / #E4E4E7 / #D08770 / #71717A`（`README.zh-CN.md:97-101`、`CONTRIBUTING_AI.md:15-18`、`SPEC.md:57-61`、`spec/philosophy.md:39-43`、`protocol/src/anaphase.rs:98-99`）；`CONTRIBUTING_AI.md:3` 自称 **ground-truth design specification**。
- **当轮实际**：`ADR-0015` D1 已换 lumtact 令牌同源；`:196`「tokens 以 `lumtact-tokens.css` 为**单一事实源**」。
- **状态**：**第二真源 / 已腐**；统一指向 ADR-0015 + 外部 lumtact 路径，**不删旧文、不新写色板**。

### 5.7 `cli/src/main.rs:93-95` 与 `:488-490`
- **写了什么**：静态页 CSS **硬编码 8 个色值，两处重复**。
- **当轮实际**：这是**当轮真在跑的 Web 出口**，却没走令牌层。
- **状态**：**「最具体的『从头搭建』诱因」**；若要收口属 ② 待裁，今天只登记。

### 5.8 `docs/dom-contract.md:9-10, 26-77, 117-140`
- **写了什么**：声称由 `web/tests/dom_contract_scan.py` 生成并与 `dom_contract_test.js` 比对；冻结表含 `base.html`/`chat.js`/`session_list.js`/`.theme-switch`；`ADR-0015:126` 列 `tokens.html`(132L)。
- **当轮实际**：上述文件在 rs 树中**全部不在**；rs 的 30 个 `.html`/`.js` 全在 `docs/` 与 `tools/`。
- **状态**：**「契约在、资产可重建态」**；`tools/web_removal_probe.js` 给的是可判据移除路径（需 `events-dir` + 基线，**本轮未跑，不写成已验**）。

### 5.9 lodestone 跨仓跨版本
- **写了什么**：卡片形状写「CommonMark 正文（人读）+ HTML 注释（机器读 DAG）」。
- **当轮实际**：`lodestone-spec` README「current release v1.3.0」、`spec/v1.3.md` frozen；`lodestone-md` README「Implements v2.0-draft」「v2 **drops** HTML-comment JSON」；`file-is-current-state` / `conflict-free` 两 README **0 命中**。
- **状态**：**「卡片形态锚在 v1.3，参考实现已走 v2 ⇒ 跨版本待验映射」**；两仓标为**另族、本轮不改**；三套 L 编号**同名不同物**。

### 5.10 ADR / 触发状态
- **写了什么 / 当轮实际**：`ADR-0015` **Accepted**；`ADR-0021` **Proposed（待人类批准）**、`:9`「批准前不得动 `web/` 生产资产」；`ADR-0048` **Proposed**。
- **状态**：`PLAN:277`「**场景已登记，触发未到**」；**② 等 owner**，不派生下一格。

## 二、"别找回错"的两组边界

- **同名不同物（禁混用）**：`[tool]:[calc]` 是**语义标签**（`snapshot.rs:54-56`）／`[think:N]` 是 `transport/src/screen.rs` 的 **PTY 字节还原量具**（本季误判过五次）／`dom-contract.md` 管 DOM `id/class`／`ADR-0048.index:127` 管 K11 装配层词表。
- **未取回的资料不参与判断**：17 个外部链接本轮**未取回**，一律不写成"已核"。要核就跑：
  ```
  git ls-remote https://github.com/Jasonmilk/Cellrix.git refs/heads/rs
  curl -sSL https://raw.githubusercontent.com/<owner>/<repo>/<sha>/<path>
  ```

## 三、裁决记录（未立项意图 · 只记录）

### 3.1 总判
> **不立项子协议、不新协议文本、不新 crate、不新枚举、不新面。**
> 挂 `ADR-0015`（Accepted）为锚，复用既有五层：令牌层 · 组件资产层 · DOM 钩子层 · 策略层（`presentation.rs`）· 协议层（`theme_version` + `view_hash`）。
> "前瞻 / 通用"的实现方式是**留互操作口子**，不是把外部体系搬进来。

### 3.2 最硬反证（仓内自证）
`docs/spec/contract.md` 本身就是"管协议的协议"，**已腐**（见 5.1 对照表）。
⇒ 协议文档是手写声明；**没有能红的校验就会漂**；多立一份只多一份第二真相。
防腐烂的既有答案（四件已在跑）：生成物 + 漂移即红（`dom-contract.md:9-10`）· 双向词表校验（`ADR-0048.index:127`）· 索由正文生成（`README.md:50`）· 跨仓同批 + 版本门（K18 / `version_matrix_check.js`）。

### 3.3 "先用完再提炼"（owner 原判，仓内先例）
`PLAN:522-525`「等它被证明需要类型化再升格（**胶体 → 晶体**）」；`PLAN:405/422`「附录 B · 未立项意图，只记录 …… 防止知识腐烂」。

### 3.4 治理缺口（三件，全复用既有，均 ② 待裁）
| 件 | 落点 | 状态 |
|---|---|---|
| Accountable 命名权威源 | 谁定义 / 变更"同一表达"由人类指定 | **② 待 owner 裁** |
| 机械双向校验 | 照 `dom_contract_scan.py` / `ADR-0048.index:127`：生成物 + 漂移即红 + 声明式 SKIP | **② 待裁**（该脚本不在 rs 树，见 5.8） |
| 版本锚 | `HashContext.theme_version` **已有，零新增字段**；建议把 `view = f(state)` 精确为 `f(state, theme_version)` | **② 待裁措辞** |

### 3.5 三条升格条件（当轮**一条不满足**）
1. 出现**第二个独立实现**（跨仓/跨语言消费者）必须按同一词表互操作；
2. 词表要进入 `view_hash` 之外的**签名/共识域**；
3. **真实触发已到**，且 `PROTOCOL_VERSION` / K18 / 老客户端 fail-closed 告知三件备妥。

**当轮事实**：rs 树 `web/` 0 文件；`ADR-0021`/`ADR-0048` 均 **Proposed**；`PLAN:277`「场景已登记，触发未到」。

### 3.6 触发后落点（**不是今天**）
往 `docs/spec/contract.md` **追加一节**（它本就是契约分卷），**不新建协议文件**；同时备妥版本号、K18 同批、老客户端告知。

## 四、边界（防过度解读）
- 全部坐标为**静态逐字读**（零 `cargo`、零 PTY、未写用户仓外状态）；`dom_contract_scan.py` / `adr_anchor.js` / `web_removal_probe.js` / K18 / `version_matrix_check.js` / `no_renderer_compares_the_mode` **只核到源码与文档陈述，未运行**。
- 契约分卷的"漂"是**逐行静态对照**，不是跑出来的验收读数。
- 外部标准（W3C DTCG 2025.10 / shadcn / Anthropic / OpenAI）**只作前沿旁证，样本有限、标未验证，不作判据**。
- `ADR` 批准、签署、修改归人类 Accountable；AI 一律提议权。
- **不派生下一格、不挂新待裁项、不替 owner 写"通过"**。

### 5.11 `ui/src/renderer.rs:261` 的 `Rgb(60, 60, 80)`（2026-12-11 · 归 5.6 同族，不单独裁）
- **写了什么 / 当轮实际**：F4 整行反色引入的**第 6 处**同族字面量（前 5 处在 5.6）。
- **状态**：**第二真源族成员**，与 5.6 合并管理；**不单独裁**，等令牌层接线时统一收口。

### 复核锚点（2026-12-11 · 追加，不改上文）
- 上文「当轮锚点」`c49efc29…` 为**建档时**锚点，**保留为历史**；
- 复查锚点（本轮）：`Cellrix/rs = 159c24de`（本文件后续追加皆以此为基线）。
- 口径：**锚点逐轮重取，不覆写旧行**。

## 六、B2 措辞落定：权威源在**代码侧**，文档只是派生物（2026-12-11）

**三个箱子别指错**（上一版把"以 ADR-0015 为准"当答案，指错了箱子）：

| 箱子 | 管什么 | 不管什么 |
|---|---|---|
| `ADR-0015` | **视觉令牌**（tokens / 组件只 `var()` / 拒框架） | 不管 DOM `id/class`、不管语义词表 |
| `docs/dom-contract.md` | **DOM `id` / `class`**（由 `dom_contract_scan.py` 生成比对） | 不管节点类型词表 |
| `ADR-0048.index` | **K11 装配层**词表（会话/装配相关） | 不管协议 `NodeType` |

**正解（本轮落定）**：
1. **权威源 = 代码侧 `NodeType` + 唯一词表函数**（`protocol/src/snapshot.rs` 的枚举 + 降级路径）；
2. **文档是派生物**：`docs/spec/contract.md` 应从代码**抽取生成**，不得手写第二份；
3. **人（owner）是 Accountable**：加词/删词/改义由人裁，代码是事实、文档是投影。

**当前状态**：`tools/docs_vocab_readout.py` 只**报数**（rc 恒 0）；
接成红门（`docs_vocab_equals_code_vocab`）属 **②**，接线前须先处理两件：
① `doc_only` 里 `node_type` 是**表格列名非词表词**（需分列，否则门永久红）；
② `code_only` 16 项需 owner 决定"补文档"还是"承认文档只覆盖子集"。

**可复现**（不存 sha，按 `README.md:8`「要读数跑命令」）：
```
git ls-remote https://github.com/Jasonmilk/Cellrix.git refs/heads/rs
python3 tools/docs_vocab_readout.py
```

## 七、B1 门候选（**待 owner 裁**，未接线）

### 7.1 现在的读数（`python3 tools/docs_vocab_readout.py`）

| 项 | 数 | 内容 |
|---|---|---|
| **①a 文档残留旧词**（doc 有、code 无） | **2** | `status_bar` · `tab_bar`（代码已删，文档还留着） |
| 非词表词（**不参与判据**） | 1 | `node_type`（表格列名） |
| **② 文档漏写新词**（code 有、doc 无） | **16** | `state_tree/action_button/progress_bar/code_diff/metrics/tag_strip/unknown` + `run_started/run_finished/stream_error` + `text_message_start/content/end` + `tool_call_start/end` + `manifest` |

### 7.2 门候选的三条形状（择一，**我不替你选**）

| 形状 | 判据 | 代价 |
|---|---|---|
| **A 只判真漂** | `①a == 0`（旧的 `status_bar`/`tab_bar` 必须从文档移除或标注历史） | 最小；不动 16 项缺口 |
| **B 双向全等** | `①a == 0 && ② == 0` | 要求文档覆盖全部 11 事件 + 8 类型；**要么补文档，要么承认"文档只覆盖子集"并写进判据** |
| **C 读数进报告** | 不判红，只在 CI 日志打印 | 现状；腐烂可见但不阻塞 |

### 7.3 链-6 七要素（按新版；接门前必须齐）

| # | 要素 | 本候选取值 |
|---|---|---|
| 1 | **触发条件（须可观测）** | **接线时把当时的 `①a` 记为基线**；之后 `①a` **大于基线**（即**新出现**的残留旧词）连续两次 ⇒ 触发 |
| 2 | **补偿控制** | 接线后文档不同步 ⇒ 红；补文档/标注历史为**唯一**补偿动作 |
| 3 | **日落** | **2027-01-31（距接线 51 天）**复查：若期间 `①a` **从未超过基线** ⇒ 说明文档已稳定 ⇒ 门降为"只报数" |
| 4 | **风险接受** | 接受"门可能因文档补全节奏而红"；**不接受**"把 `①b`（列名）算进判据" |
| 5 | **回退条件** | 出现"文档正确但门红"的证据（抽取器误判）⇒ 立刻回退到读数版 |
| 6 | **不对称性** | 门**只判"文档残留旧词"（①a）**；**②"文档漏写新词"不入判据**（子集声明下，漏写由声明覆盖，见 7.4） |
| 7 | **一个硬前提失败即回退** | 硬前提 = **抽取器必须先通过变异自证**（文档加假词 ⇒ 必须红）；自证不过 ⇒ 门不得启用 |

### 7.4 一个待裁问题（形状与 16 项合并）

**问题**：`docs/spec/contract.md` 应当是**完整词表**，还是**子集声明**？

| 选项 | 含义 | 判据后果 |
|---|---|---|
| **完整词表** | 文档必须覆盖 11 事件 + 8 类型（补 16 项） | 门可为**双向全等**（`①a == 0 && ② == 0`） |
| **子集声明** | 文档**明写**"只覆盖 X 类，其余以代码为准" | 门只判 `①a == 0`，且必须检查**那句声明存在** |

**已裁（owner 2026-12-11）**：**子集声明**，**签署人 = owner 本人**。
⇒ 文档必须含一句**显式子集声明**（"本文档只覆盖 X，其余以代码为准"）；**声明不存在 ⇒ 红**。
⇒ 判据 = `①a ≤ 基线`（残留旧词不增加）**且** `声明存在`；**`②` 不入判据**。

**接线前仍有一道硬前提**：抽取器**变异自证**必须先过（见 7.3 第 7 项）。

### 7.5 接线后的实际判据命名（2026-12-11 · 订正）

原先写作"声明存在 ⇒ 红/绿"，**机器实际是双字符串断言**：`①a == 0` + 字面量「子集声明」出现。
**不解析字段 ⇒ 声明可被写成空话仍绿**。故：
- 现名：**双字符串断言**（诚实命名，不改判据）；
- 升级（未做）：节内机器可读字段 + 解析断言。
