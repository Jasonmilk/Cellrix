# Stage 2 · Stage 0 消费契约接入 Cellrix WebUI（2026-12-24）

- 状态：**Stage 0 consumer contract baseline pass**（非“全 Stage 1 v17 偏好已接入”，非品味通过）
- 进入授权：人类在 2026-12-24 说“确认!”（Stage 1 v17 + Stage 2）；随后“接受A”（A1：修改 Stage 0 render_path，原生 WebUI 消费 `/api/state`，`/frame` 仅终端 TUI）。
- 改动基线：Cellrix HEAD `11cf627` 上只改 `cli/src/serve.rs`。

## 入口与 A1 修订

- 原 Stage 0 manifest（`42cae8…`）不动；新 A1 manifest：`DSH-STAGE-0-CONSUMPTION-CONTRACT-A1.json`（`251c14ca…`）。
- `consumer.render_path` 改为：原生 WebUI `/` 消费同一 `SemanticSnapshot` 的 `/api/state`；`/frame` 维持终端 TUI（I.84）。
- A1 同时把 C4 的“Web 自绘一层不进 /frame”改为 `snapshot_bypass/web-local-layer`，把 determinism 改为 `/api/state` 语义投影（忽略 `took_ms`）；不改变 20 roles / 8 relations / 5 state channels / tierSource。
- 人类原话“接受A”单：`STAGE2-A1-ACCEPTANCE-2026-12-24.json`。未代签。

## 改了什么（`cli/src/serve.rs`）

- 20 个 Stage 0 token 进入 `:root`：可复用的用 `var(--wb-*)`/`var(--brand)` 别名；`--sys-overview-mark` light `#949494` / dark `#666666`；`--selection-container-surface` 经现有 `--wb-selection-bg`（light `#D9EAF4`, dark `#223743`）；其余 focus/motion/overview 角色按 contract 值声明。
- Focus：`#composer` 是 `data-focus-owner`，`#inp` 是 `data-focus-input`；去掉 `#inp:focus-visible` 自带 outline，只在 owner 上画 2px solid / 2px offset；`#topbar` 是 `data-focus-clip`，`#transcript` 是 `data-focus-scroll`，实际使用 contract 的两条 CSS 规则。
- Overview：`#turnOverview`/`#turnOverviewTrack` 在桌面宽屏显示；**mark 由 `/api/state.messages.items` 的 driver 回合动态生成**（当前 9 个，不是静态占位），点按滚动到对应消息；高度按 `--overview-count` 与 `overview-ladder-pitch/maxBlock` 计算（当前 300px，封顶 420）；窄屏隐藏。
- `#chatView` 包裹 `#messages`（`.msg-ai`）与 `#live`；`#messages` 是 Stage0 `contentProbe`。会话树 root summary 加 `turn-outline-row`（当前 23 行均 ≥44px）。
- 添加 Stage0 wiring 单测（20 token、focus hooks、index anchors、msg-ai、outline row）；更新 4 条旧的精确标签断言以容纳新属性/class（仍检查原语义）。

## 读数

**旧 DSH v13 contract verifier 直接打 live**（只读，`--source` = 7f3e4f2/lumtract@1.8.0+2026-12-23）：

| | 前（11cf627） | 后（本次） |
|---|---|---|
| verdict | fail | **pass** |
| pass / fail / skipped / total | 12 / 9 / 0 / 21 | **21 / 0 / 0 / 21** |
| report | `contract-before.json` sha `60c3f7cc…` | `contract-after-a/b.json` sha `e0efbc29a7e83506d7f7bf599cddf0a484a04ce1d14f66a195a5d1c0162a0dee` |

- 升级前 9 个红：focus-channels、computed-tokens、focus-ownership、focus-owner-live、focus-clip-live、focus-scroll-live、index-ladder、index-ladder-independence、outline-rows。
- 后 21/21；`implementation.index-ladder` rail 44×300、9 marks centers 22/54/86/…、maxHeight 420、overflowY auto；`implementation.outline-rows` 23 行；computed tokens 42 个（light+dark）全匹配。
- 连跑两次 contract report 字节一致：`cmp=0`，报告 sha `e0efbc29…`（after-a/after-b）；`/api/state` 同状态两次 sha `8904d78c…`。
- `cargo test -p cellrix-cli --bin cellrix-cli`：**18 passed**（含新 stage2 wiring 单测）。
- `cargo test -p cellrix-cli --test serve_is_loopback_read_only`：**12 passed**。
- `cargo test -p cellrix-cli --no-fail-fast`：**600s 超时（exit 124）**，不能宣称全包绿；已完成的 target 均 pass。
- live：up19（pid 82604，50050/50051/50052/50061/60052/60053），同一 root `run-99383…` 18 条消息已恢复；页面标题/消息/主题正常，截图为 `live-1440.png`、`live-390.png`。CDP 采集：18 messages、theme dark、overview true、owner 1。 

## 仍然显形、不算“通过”的部分

- **C4 注入未做**：`snapshot_bypass/web-local-layer` 没有红色注入夹具；只做了 A1 后的基线语义对账与两次同态验证。`INJ.C4.state-nondeterminism` 也未做负向注入。
- **v17 light-demo 的偏好级检查没有整套复跑**：mobile-focus-viewport、composer-hint-slot、composer-action-zone、screen-budget、water-gleam-restraint 等属于 Stage 1 轻看稿/偏好轨；本次只证明 Stage 0 consumer baseline 21/21。不能把 21/21 写成 v17 全量接入或品味通过。
- **S1-G-07 真机软键盘未验证**：仍 registered_unverified；本次是 CDP 模拟。
- `--sys-overview-mark` 与 `--wb-selection-bg` 的新值来自 Stage0/v14 contract；cellrix 的 `--wb-selection-bg` 从旧候选变为 `#D9EAF4`/`#223743`（已批准 v14 推导值）。
- 没有开 Gate C、没有长第五件、没有新增审计层/端点、没有新增第二主题层；品味轴仍 `未验收`/`UNASSIGNED`；无代签。
