# Cellrix (`cx`)

> **An Intent-Driven, Deterministic, Spatial-Semantic Terminal UI Protocol and High-Performance Runtime.**
> Aligned with the **CommonIntents-144 (`CI-144`)** Protocol Family.
> **Ecosystem Integrated**: Tuck (Security) + Helix-Mind (Memory/Cognition) + Anaphase (Orchestration) + Tentacle (Tool Execution)

**本文件只留指针。** 状态、判据、规格、决策、键位都不存在这里 —— 每一条都指向正本。
**徽章与计数一律不写**（会腐：本文件曾长期挂 `240/240`，而实际判据早已是 483 条）⇒ **要读数就跑命令**。

## Quick start

```bash
cargo build --release --workspace                                      # 1. 构建一次
./target/release/cellrix-cli snapshot --mode stdio \
    --exec "$PWD/target/release/mock-agent"                            # 2. 无 TTY 也能跑：握手 → 快照 → 布局（接 mock-agent）
./target/release/cellrix-cli run --mode stdio \
    --exec "$PWD/target/release/mock-agent"                            # 3. TUI（需真终端）
cargo test --all-features                                              # 4. 自证：判据是否仍绿（CI 同一条命令）
```

**事件流要落盘时，落点一律由调用方注入（CLI 不读钟、不读 env）**：
`--intent-stream/--intent-period/--intent-time`（确认行）· `--mode-stream`（模式行，**必须与 `--intent-period/--intent-time` 一起给**）。
三类行同 `period_id`、各自按"该类已有最大 `seq` + 1"编号 ⇒ 按单号可拼成全貌（边界判读见 `docs/VISION.md` 文末 §附）。

**`--exec` 填二进制路径，不要填 `cargo run …`** —— CLI 会自动给子进程 argv 补 `--mode stdio`，填 cargo 会把参数吞掉（实测 `Invalid handshake response`）。
**第 3 条是本仓当前唯一的 UI 入口**（`cellrix-cli run` / `audit`，见 `cli/src/main.rs:20`、`:37`）；无 TTY 时第 2 条即为该链路的 headless 等价自检。
旧的「一键直达浏览器」入口 **`up` 不在本仓** —— 它在 `anaphase-helix` 仓（`anaphase-helix/src/bin/up.rs`，`cargo run --bin up -- --cockpit`），前提是该仓 checkout 在侧。
本仓 `cellrix-web`/`web/` 已不存在（`cargo run -p cellrix-web --bin up` 为 2026-09 旧文，现不可解析）。
运行手册（首次配置 · 失败时怎么读 · 绑定配对 · 界面选择 · 重复运行）**不再复制在本文件**：
正本 = 本文件 2026-12-03 之前的 §6 全节（`git show a506aae:README.md`，§6.1–§6.10，206 行）。

## 按问题找正本（单仓指针 `ls`/`git show` 可取回；兄弟仓指针需平铺 checkout，成立条件见各行）

| 我要回答的问题 | 正本 |
|---|---|
| **判据还绿吗？怎么自证？** | `cargo test --all-features` · 三个手按入口 `docs/observations/acceptance-entrypoints.md` · `tools/accept_all.sh`（`bash` 起跑；夹具口径见脚本头注释）· `tools/adr_anchor.js`（`node` 起跑：无参校验 / `--refresh` 重生成 lock.json） |
| **为什么这么设计（宪法 / 哲学）？** | `docs/VISION.md`（方向）· `docs/DNA.md`（不可变原则 8 条）· `docs/spec/philosophy.md`（碳硅同构 · 美学 · 确定性 · 节能） |
| **架构与分层？** | `docs/spec/architecture.md` · `docs/SPEC.md`（规格总卷）· `docs/spec/contract.md`（协议契约） |
| **协议网格 / 槽位 / 资源边界？** | `docs/spec/grids.md` · `docs/dom-contract.md`（跨资产契约，冻结）· `docs/spec/positioning.md` |
| **现在做到哪 / 下一步 / 弃用了什么？** | `docs/PLAN.md`（导航牌）· `docs/GROWTH.md`（最近 3 次健康快照）· `docs/DEPRECATE.md`（弃用与迁移） |
| **AI 会话怎么加载本仓？** | `docs/RNA.md`（三层加载协议 + 协作铁律）· `docs/CONTRIBUTING_AI.md` |
| **遇到怪事 / 是否已知问题？** | `../helix-mind/docs/helixECO/register/KNOWN_ISSUES.md`（**唯一**跨仓登记册，区分【待裁决】与【没人做】）〔兄弟仓：需 `helix-mind` 与本仓平铺〕 |
| **生态入口 / 跨仓状态在哪？** | `../helix-mind/docs/helixECO/handoff/HANDOFF.md`（≤40 行指针，状态不存）· `../helix-mind/docs/helixECO/ECOSYSTEM.md`〔兄弟仓：需 `helix-mind` 平铺〕 |
| **键位？** | 正本 = `ui/src/keymap.rs`（`cargo test -p cellrix-ui --lib keymap`）；人读表见 `git show a506aae:README.md` §5 |
| **行预算 / 坑登记 / 豁免？** | 本仓**无** `ci/`：坑与允许量只在 `anaphase-helix` 仓（`anaphase-helix/ci/pits.toml` · `anaphase-helix/ci/baseline.toml`）〔兄弟仓：需 `anaphase-helix` 平铺〕 |

## 决策（ADR）

ADR 全在 `docs/decisions/`（文件名即标题，`状态` 在文件头；`ls docs/decisions` 可复算份数）。
跨仓机器可读清单 = `docs/adr-ecosystem.lock.json`（**派生产物**，`node tools/adr_anchor.js --refresh` 重生成；`node tools/adr_anchor.js` 只校验）。

CPPC 两卷：**历史愿景卷** `docs/vision/cppc-v1.1.0.md` · **现行技术方案** `docs/vision/cppc-v2.2.0.md`。
两者的从属关系不在此复述 —— 由 `docs/decisions/ADR-0050-cppc-is-an-implementation-not-the-north-star.md`（`Cellrix.ADR-0050`）单独承载。

## 起整条生态链路（这里只放指引，命令的正本不在此）

Cellrix 自己**不拉起**任何生态服务：它只消费（HTTP / 子进程 / slice 文件）。
逐服务的**实测启动命令、端口、探活方式、以及三个实测踩过的坑**写在
`../helix-mind/docs/helixECO/ECOSYSTEM.md` 的「启动顺序（2026-12-04 全链实测）」一节（append-only 追加，含反样本）。

最短的那三句口径（细节仍看正本）：

- **Tentacle 必须 gRPC**（`--transport grpc --grpc-port 50051`）；用 HTTP 起会表现为 `grpc-status header missing … 404`，很像"服务挂了"。
- **anaphase 的 rails 默认开**，demo 知识库会把任意输入截走（`rail citation answer (0 tokens)`）⇒ 测工具链要先 `enabled = false`。
- **`HELIX_CODEX` 用绝对路径**：缺省是相对路径，工作目录不对就 pipeline `Unbound`（工具"没执行"的真因）。

## 面计数（带口径，可复算）

```bash
node tools/surface-count.js
```

输出会把**口径印在数字旁边**（这是重点：今天手写 grep 数出过 6/3/3，真值是 5/0/4 ——
把 clap 自动生成的 `help` 算子命令、把 `#[cfg(test)]` 里的夹具 `TcpListener::bind` 算成监听面、只数一个文件还把去重前后混着说）。

- CLI 子命令：`--help` 的 Commands 段，**排除** clap 自动生成的 `help`
- anaphase 路由：`src/main.rs` 的 `.route(` 计数
- Tuck 路由： +  的 `.route("…")`，**按路径去重**
- Cellrix HTTP 监听面：`TcpListener::bind`／`axum::serve`，**排除** `#[cfg(test)]` 之后的行与 UDS 的 `UnixListener`

退出码：`0` 与账本一致 · `1` 不一致 · `4` 兄弟仓不在（**不可量，不是绿**）。
CI 只 checkout 本仓 ⇒ 它是**仅本地门**（已登记在 `tools/gate_inventory_check.js` 的仅本地清单里）。

## 状态不存这里

`2026-08-30` 的 P0–P6 完成快照、`327`/`349` 条用例计数、逐 crate 覆盖率表、§1 哲学正文、§2 CI-144 论证、§3 crate 架构表、§4 美学板、§5 键位全表、§7 证轨与测试细则、§8 phyt-DNA 方法论表 —— 都曾在本文件里，**已腐**。
取回路径：`git show a506aae:README.md`（逐节原文），不要在本文件重建副本。

## License

MIT — see [LICENSE](LICENSE).
