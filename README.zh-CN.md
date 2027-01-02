# Cellrix (`cx`)

> **一个意图驱动、确定性、空间语义的终端 UI 协议与高性能运行时。**
> 对齐 **CommonIntents-144 (`CI-144`)** 协议家族；生态：Tuck（安全）· Helix-Mind（记忆/认知）·
> FlowModus（模型声明/路由裁决）· Anaphase（编排/执行）· Tentacle（工具）。

本文件讲清楚 **为什么有 Cellrix、它是什么、怎么跑**。状态/计数/判据以命令与各正本为准，
本文件不冻结数字或运行结果。

## 从这里开始（按问题找正本）

| 我要回答的问题 | 正本 |
|---|---|
| **AI 会话怎么加载本仓？** | `docs/RNA.md`（三层加载）· `docs/CONTRIBUTING_AI.md` |
| **为什么这么设计？** | `docs/VISION.md` · `docs/DNA.md` · `docs/spec/philosophy.md` |
| **架构 / 协议 / 网格？** | `docs/spec/architecture.md` · `docs/SPEC.md` · `docs/spec/contract.md` · `docs/spec/grids.md` · `docs/dom-contract.md` |
| **判据还绿吗？** | `cargo test --all-features` · `docs/observations/acceptance-entrypoints.md` · `tools/accept_all.sh` · `tools/adr_anchor.js` |
| **现在做到哪 / 弃用了什么？** | `docs/PLAN.md` · `docs/GROWTH.md` · `docs/DEPRECATE.md` · `docs/PLAN-llm-usage-and-flowmodus-bridge.md` |
| **决策（ADR）？** | `docs/decisions/`；机器锁 `docs/adr-ecosystem.lock.json`，`node tools/adr_anchor.js --refresh` 重生成 |
| **模型选择 / 窗口显示？** | `docs/decisions/ADR-0051-model-selection-consumption.md` · `../anaphase-helix/docs/decisions/ADR-0056-conversation-model-preference-and-pure-routing.md` · `../FlowModus/docs/engineering-manual/route-api-v1.md` |
| **对话工作台 UI 怎么设计 / 验收？** | `docs/PLAN-conversation-ui-2026-12-22.md` · `docs/handoff/db-agent-conversation-ui-implementation.md` · `docs/reviews/db-agent-ui-result-2026-12-22.md` · `docs/reviews/lead-final-review-2026-12-22.md` · 语义令牌（candidate）`../lumtract/web-viewer/public/docs/engineering-guide/tokens/conversation-workbench-semantics.md` |
| **改内嵌页面 / 测试？** | `cli/src/serve.rs`（`projection_note_tests` / `llm_options_tests`）· `docs/PLAN-conversation-ui-2026-12-22.md` |
| **键位？** | `ui/assets/keymap.json`（数据正本；`cargo test -p cellrix-ui --lib keymap`） |
| **遇到怪事 / 跨仓状态？** | `../helix-mind/docs/helixECO/register/KNOWN_ISSUES.md` · `../helix-mind/docs/helixECO/ECOSYSTEM.md`（兄弟仓平铺） |
| **行预算 / 坑登记？** | `../anaphase-helix/ci/pits.toml` · `../anaphase-helix/ci/baseline.toml` |

## 1 · 核心理念：为什么需要 Cellrix？

传统 TUI / GUI 是给碳基视觉设计的：以绝对坐标渲染像素或原始字符。硅基智能体与之交互，
要么解析杂乱的文本日志，要么做昂贵的视觉 OCR。

**Cellrix 架起碳基与硅基认知之间的桥梁。** 它把屏幕视为**确定性的语义化网格**，而非
原始画布：对人是可读的界面，对智能体是同一份事实的语义拓扑。

- **对人眼**：语义节点投影为安静、可阅读、低干扰的视觉布局。
- **对智能体**：同一份节点/槽位/网格可寻址，不靠截图或 OCR。
- 核心命题：**人看见的、Agent 感知到的，是同一份事实的不同投影。**

## 2 · CI-144 协议家族合规

Cellrix 与 **CommonIntents-144 (`CI-144`)** 协议家族对齐：

- **CIN7 (`INTENT-7`)**：意图模式与语义快照字段。
- **CIC13 (`CAPABILITY-13`)**：能力授权、确认与动作面。
- **CIB19 (`BIND-19`)**：传输绑定、心跳与超时语义。

具体契约以 `docs/spec/contract.md`、`docs/SPEC.md` 与协议源码为正本；本文件不复制会变的
字段表和上限数字。

## 3 · 工作空间架构

工作空间按变化轴拆成解耦 crate：

```text
Cellrix/
├── protocol/     # CI-144 意图/快照/能力契约；零依赖，可 WASM
├── layout/       # 纯数学布局/焦点/空间投影
├── ui/           # TUI 组件；AppState 与终端 IO 解耦
├── transport/    # UDS / stdio 多客户端传输
├── cli/          # `cellrix-cli`（cx）与内嵌 `serve` 页面
├── mock-agent/   # 确定性夹具
└── live-agent/   # 实时生态适配
```

`web-ui/` 是历史/辅助资产目录；当前用户可见的对话工作台由 `cli/src/serve.rs` 提供，
只读消费 Anaphase 快照，经 `/api/action` 转发 manifest 已声明的动作。

### 3.1 · 对称的 Wayland 风格多客户端多路复用

`cellrix-transport` 做 UDS 多路复用：Cellrix 是显示服务器，Agent 是客户端。活跃客户端
走完整快照反序列化；非活跃客户端用轻量标签嗅探跳过重负载。设计细节见
`docs/spec/architecture.md` 与 `protocol/` / `transport/` 源码。

## 4 · 设计哲学：Lumtact（水之波光）

**Lumtact（水之波光）是灵魂——设计理念、约束与目的推导的本体；Lumtract 是推导/校验工具。**
颜色、圆角、字号都不是“水之波光本质”，而是具体目的 + 约束挤压后的可追溯选择；
暗色、水蓝、微光、圆角都只是 `[GENE]` / `[PURPOSE]` 候选，不是公理。

Cellrix 的界面设计遵守 Lumtact 的推导链，消费 `--wb-*` 对话工作台语义角色
（link / tag / hashtag / inline code / highlight / status / ink / surface）。该语义层目前是
**candidate**，待人类签署：

- `../lumtract/VISION.md`
- `../lumtract/web-viewer/src/design/lumtact-tokens.css`（token 值）
- `../lumtract/web-viewer/public/docs/engineering-guide/tokens/conversation-workbench-semantics.md`
- `docs/PLAN-webui-theme.md`（Cellrix 主题消费面）

> 设计值不靠“某个产品看起来舒服”做权威推导；外部产品只作 `[ENG]` 参考。
> [PHYS]/[ENG]/[GENE]/[PURPOSE] 来源标注仍是硬要求。

## 5 · 交互与键盘

键位是数据，不是代码分支：**正本在 `ui/assets/keymap.json`**。TUI 的常用读数（按该文件
当前定义，具体以数据为准）：

- `Tab`：切换交互模式；`Ctrl+E`：切换视图；`F3`：选择 frame
- `Alt+T`：展开/折叠思考；`Alt+↑/↓`：过程带前后翻
- `Alt+J/K`：下一段/上一段会话；`Alt+R`：继续所选会话
- `Ctrl+B`：显示/隐藏侧栏；`Ctrl+G`：展开/收起详细状态
- `PgUp/PgDn`：滚动；`Enter`：执行当前焦点

**对话工作台（Web）**的键位：`Enter` 发送 / `Shift+Enter` 换行（发送键模式可在页面里切换为
`Ctrl/Cmd+Enter`）；生成中 `Enter` 只做“本轮结束后发送”的**排队**；不再静默打断或 steer。
UI 的标签四型、悬停四档与 44px 热区见
`../lumtract/web-viewer/public/docs/engineering-guide/interaction/feedback-and-states.md`。

## 6 · 快速开始

### 6.1 前置条件

```bash
rustup default stable
# 如需 WASM 布局求解器：
rustup target add wasm32-unknown-unknown
```

### 6.2 构建并跑 TUI / headless 自检

```bash
cargo build --release --workspace

# headless 自检（连接内置 mock-agent）
./target/release/cellrix-cli snapshot --mode stdio --exec "$PWD/target/release/mock-agent"

# 交互式 TUI（真终端；按 --help 选择模式）
./target/release/cellrix-cli run --mode stdio --exec "$PWD/target/release/mock-agent"
```

**`--exec` 填二进制路径，不要填 `cargo run …`**（CLI 会自动补 `--mode stdio`，cargo 会吞参数）。

### 6.3 对话工作台（`serve`）

`cellrix-cli serve ...` 的内嵌页面是完整对话工作台：全高左栏 + 主区局部 Header + 单列阅读流 +
底部整块 composer；模型选择位于 composer 工具行（默认 / 自动 / 指定模型 / 偏好组）。
选择经 CAP `set_model_preference` 保存，**下一个 Turn 生效**；窗口剩余为
`context_window - 估算输入 - max_output_tokens 预留`，未知时显示「窗口未知」。

`GET /api/llm-options` 只由 Cellrix 后端读取 FlowModus 公共投影 `/api/projection`（内嵌
`contract` + 非秘密连接阶段，不把「已授权」当「可调用」）；**浏览器不直连
FlowModus，Cellrix 不持有供应商 key、不做网关、不计算额度**。

**整链启动**（Tentacle → Tuck → Mind → FlowModus → Anaphase → Cellrix）不在本仓：

```bash
# 在 ../anaphase-helix 下
cargo run --bin up
```

端口/探活见 `../anaphase-helix/ecosystem/chain.json` 与
`../helix-mind/docs/helixECO/ECOSYSTEM.md`。三条最短口径：**Tentacle 必须 gRPC**；
**Anaphase 的 rails 默认开会截走输入**（测工具链前 `enabled = false`）；**`HELIX_CODEX` 用绝对路径**。

## 7 · 测试与验证

```bash
cargo test --all-features
cargo test -p cellrix-cli --bin cellrix-cli          # serve 页面契约 / 模型桥定向
python3 -c 'import re,pathlib; s=pathlib.Path("cli/src/serve.rs").read_text(); a=s.index("let html = r##\"")+len("let html = r##\""); b=s.index("\"##;",a); pathlib.Path("/tmp/cellrix-page.js").write_text(re.search(r"<script>(.*)</script>", s[a:b], re.S).group(1))' && node --check /tmp/cellrix-page.js
node tools/adr_anchor.js
node tools/surface-count.js
```

`cargo test --all-features` 目前有已登记的基线红，**不是本轮 UI 均绿**；具体以
`docs/reviews/lead-final-review-2026-12-22.md` 的基线回放为准。UI 验收还要求真实截图/
computed style（见 `docs/reviews/db-agent-ui-result-2026-12-22.md`），不以“字符串存在”代替。

改内嵌页面时注意：`cli/src/serve.rs` 是 raw string（`r##"..."##`），JS 必须抽出来
`node --check`；页面源码不得出现 `:hover`（悬停统一 `data-state='hover'`）；走查用隔离
`serve` 端口 + 临时 Chrome profile，不碰 live 50050/50052/50061。

## 8 · 许可证

MIT — see [LICENSE](LICENSE).
