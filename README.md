# Cellrix (`cx`)

> **An Intent-Driven, Deterministic, Spatial-Semantic Terminal UI Protocol and High-Performance Runtime.**
> Aligned with **CommonIntents-144 (`CI-144`)** · Ecosystem: Tuck（安全）· Helix-Mind（记忆/认知）· FlowModus（模型声明/路由裁决）· Anaphase（编排/执行）· Tentacle（工具）

**本文件只留指针与指引，不存状态、计数、判据或键位快照**（会腐）；读数一律跑命令。

## 快速开始

```bash
cargo build --release --workspace
./target/release/cellrix-cli snapshot --mode stdio --exec "$PWD/target/release/mock-agent"   # headless 自检
./target/release/cellrix-cli run --mode stdio --exec "$PWD/target/release/mock-agent"          # TUI（真终端）
cargo test --all-features                                                                      # 自证
```

**面板（`serve`）**：`cellrix-cli serve ...` 的内嵌页面是对话工作台（全高左栏 + 主区单栏 + 底部整块
composer），只读消费 Anaphase 快照，模型选择位于 composer 工具行（默认 / 自动 / 指定模型 / 偏好组）。
选择经 CAP `set_model_preference` 保存，**下一个 Turn 生效**；
窗口剩余 = `context_window - 估算输入 - max_output_tokens 预留`，未知显示「窗口未知」。
模型桥 `GET /api/llm-options` 只由 Cellrix 后端读 FlowModus 公共投影 `/api/projection`
（内嵌 `contract` + 非秘密连接阶段；只给纯文本模型与 routing_groups，能力未知保持 `null`，
不把「已授权」当「可调用」）；**浏览器不直连 FlowModus，Cellrix 不持有供应商 key、不做网关、不计算额度**。
细节正本：`docs/decisions/ADR-0051-model-selection-consumption.md`、`docs/decisions/ADR-0052-flowmodus-projection-adapter.md`、`docs/PLAN-llm-usage-and-flowmodus-bridge.md`。
对话工作台的方案、施工边界与交付记录：`docs/PLAN-conversation-ui-2026-12-22.md`、
`docs/handoff/db-agent-conversation-ui-implementation.md`、`docs/reviews/db-agent-ui-result-2026-12-22.md`。

整链启动（Tentacle → Tuck → Mind → FlowModus → Anaphase → Cellrix）不在本仓：用 `../anaphase-helix` 的
`cargo run --bin up`（端口/探活由 `../anaphase-helix/ecosystem/chain.json` 声明；FlowModus 读面会随 `up` 拉起）。
**`--exec` 填二进制路径，不要填 `cargo run …`**（CLI 自动补 `--mode stdio`，cargo 会吞参数）。

## 按问题找正本

| 我要回答的问题 | 正本 |
|---|---|
| **AI 会话怎么加载本仓？** | `docs/RNA.md`（三层加载）· `docs/CONTRIBUTING_AI.md` |
| **为什么这么设计？** | `docs/VISION.md` · `docs/DNA.md` · `docs/spec/philosophy.md` |
| **架构 / 协议 / 网格？** | `docs/spec/architecture.md` · `docs/SPEC.md` · `docs/spec/contract.md` · `docs/spec/grids.md` · `docs/dom-contract.md` |
| **判据还绿吗？** | `cargo test --all-features` · `docs/observations/acceptance-entrypoints.md` · `tools/accept_all.sh` · `tools/adr_anchor.js` |
| **现在做到哪 / 弃用了什么？** | `docs/PLAN.md` · `docs/GROWTH.md` · `docs/DEPRECATE.md` · `docs/PLAN-llm-usage-and-flowmodus-bridge.md` |
| **决策（ADR）？** | `docs/decisions/`（含 `ADR-0051-model-selection-consumption.md`）；机器锁 `docs/adr-ecosystem.lock.json`，`node tools/adr_anchor.js --refresh` 重生成 |
| **模型选择 / 窗口显示？** | `docs/decisions/ADR-0051-model-selection-consumption.md` · `../anaphase-helix/docs/decisions/ADR-0056-conversation-model-preference-and-pure-routing.md` · `../FlowModus/docs/engineering-manual/route-api-v1.md` |
| **对话工作台 UI 怎么设计 / 验收？** | `docs/PLAN-conversation-ui-2026-12-22.md` · `docs/handoff/db-agent-conversation-ui-implementation.md` · `docs/reviews/db-agent-ui-result-2026-12-22.md` · 语义令牌（candidate）`../lumtract/web-viewer/public/docs/engineering-guide/tokens/conversation-workbench-semantics.md` |
| **改内嵌页面 / 测试？** | `docs/PLAN-conversation-ui-2026-12-22.md` · `cli/src/serve.rs`（`projection_note_tests` / `llm_options_tests`） |
| **键位？** | `ui/src/keymap.rs`（`cargo test -p cellrix-ui --lib keymap`） |
| **遇到怪事 / 跨仓状态？** | `../helix-mind/docs/helixECO/register/KNOWN_ISSUES.md` · `../helix-mind/docs/helixECO/ECOSYSTEM.md`（兄弟仓平铺） |
| **行预算 / 坑登记？** | `../anaphase-helix/ci/pits.toml` · `../anaphase-helix/ci/baseline.toml` |

## 起整条生态链路（只放指引）

Cellrix 自己**不拉起**生态服务，只消费（HTTP / stdio 子进程 / slice 文件）。逐服务启动命令、端口、探活与踩坑见
`../helix-mind/docs/helixECO/ECOSYSTEM.md` 的启动顺序一节；`up` 见 `../anaphase-helix/src/bin/up.rs`。
三条最短口径：**Tentacle 必须 gRPC**；**Anaphase 的 rails 默认开会截走输入**（测工具链前 `enabled = false`）；
**`HELIX_CODEX` 用绝对路径**。

## 面计数

```bash
node tools/surface-count.js   # CLI 子命令 / Anaphase 路由 / Tuck 路由 / Cellrix 监听面，口径印在数字旁
```

## License

MIT — see [LICENSE](LICENSE).
