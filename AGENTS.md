# Agent 指引（Cellrix）

> 面向 AI 协作者与自动化代理。正本指针，不复制状态/计数；每次开工按下面顺序取正本。

## 开工必读（按顺序）

1. `docs/DNA.md`（宪法）→ `docs/RNA.md`（加载协议与协作铁律）→ `docs/PLAN.md`（当前阶段）→ `docs/GROWTH.md` → `docs/DEPRECATE.md`
2. 设计哲学/边界：`docs/VISION.md`；协议与架构按任务加载 `docs/spec/*`、`docs/SPEC.md`
3. 最近决策：`docs/decisions/`（模型选择见 `ADR-0051-model-selection-consumption.md`；ADR 索引与机器锁 `docs/adr-ecosystem.lock.json`，用 `node tools/adr_anchor.js` 校验，`--refresh` 重生成）
4. 模型用量/契约桥历史与边界：`docs/PLAN-llm-usage-and-flowmodus-bridge.md`

## 事实边界（不要越界）

- Cellrix 是消费侧：**不持有供应商 key、不直连供应商、不做网关/转发/用量与剩余额度计算**。
- 模型选择只经 Anaphase CAP `set_model_preference` 落地；Cellrix 后端 `GET /api/llm-options` 只是 FlowModus contract 的只读投影（纯文本模型 + routing_groups，能力未知保持 `null`）。
- 偏好的唯一事实在 Anaphase（按 conversation root 的 `.model_preferences/<root>.json`）；Cellrix 不存第二份当前选择。
- 浏览器只访问 Cellrix 自身 HTTP（回环 Host 限制）；FlowModus 端点只在 Cellrix 后端。
- 改 `cli/src/serve.rs` 内嵌页面时注意 raw string 结束标记 `"##` 与 JS/HTML 转义；改完用 `node --check` 校验内嵌脚本。

## 自证命令

```bash
cargo test --all-features
cargo test -p cellrix-cli --bin cellrix-cli llm_options_tests   # 契约桥/选择器定向测试
node tools/adr_anchor.js                                        # ADR 锚点校验（--refresh 更新 lock）
node tools/surface-count.js                                     # 监听面计数（带口径）
```

## 与生态的接线

- 整链启动（Tentacle → Tuck → Mind → FlowModus → Anaphase → Cellrix）在 `../anaphase-helix` 的
  `cargo run --bin up`；端口与探活声明正本 = `../anaphase-helix/ecosystem/chain.json` 与
  `../helix-mind/docs/helixECO/ECOSYSTEM.md`。
- FlowModus 契约/路由：`../FlowModus/docs/engineering-manual/route-api-v1.md`、`../FlowModus/docs/decisions/ADR-0109-route-api-pure-decision.md`。
- 跨仓已知问题唯一登记册：`../helix-mind/docs/helixECO/register/KNOWN_ISSUES.md`（需兄弟仓平铺）。

## 提交前

- 测试通过；架构/接口变更先写/更新 ADR；文档同步（README 只留指针与指引，不写会腐计数）；
- 不修改 `docs/DNA.md` 或 `docs/VISION.md` 原子原则（只能提议）。
