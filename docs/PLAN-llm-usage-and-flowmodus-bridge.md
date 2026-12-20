# LLM 用量显示与 FlowModus 契约桥 · 2026-12-20

## 0. 当前事实（读自 live，2026-12-20 15:40 +08）

- 最近 Helix 轮次的 `assistant/usage`：`model=agnes-2.5-flash`，
  `prompt_tokens=2066, completion_tokens=503, cached_tokens=256, reasoning_tokens=279`；
  total = prompt+completion = **2569**；cached 是 prompt 的子集，reasoning 是 completion 的子集，不能再加。
- 当前 root 两轮聚合：prompt 4116 + completion 682 = **4798 tokens**（2 次调用，都是 agnes-2.5-flash）。
- Anaphase 现在的路径是 `HttpReasoningAdapter` 直连 `reasoning_endpoint`；`reasoning_model` 来自启动配置，**不能运行时切换**。
- Anaphase 的 FlowModus 转发面在 M5 已退役；当前 FlowModus `serve` 未运行（60053 无监听）。
  FlowModus 现有 HTTP 面（`serv_cmd.rs`）：`/healthz`, `/api/status`, `/api/suppliers`,
  `/api/suppliers/probe`, `POST/DELETE /api/suppliers`；没有「按真实 query 做 route」的 HTTP 入口。

## 1. HTS 是什么？——找不到这个单位

- 在 FlowModus 和当前工作区里搜不到 `HTS`。FlowModus 的「度」是 **STE**（Standard Token Equivalent，
  标准 Token 当量），是跨供应商比较标尺，**不是账单货币**；其估算公式 ascii/4 + non-ascii/1.5（floor, min 1）。
- 钱要看 **rate card / cost**（ADR-0103 的 `cost_per_ste`、`cost_usd` 等）；当前 `registry/free/agnes-ai.json`
  的 billing `currency=""`、token_input/output=0 → 是按声明免费，**没有账单回执**，不能冒充"实际花费"。
- 所以 UI 不应写 HTS，也不应把 STE 当钱。只能展示：
  actual tokens（来自 assistant/usage）；费用字段在 FlowModus 给出可用费率前应 absent / 未计价。

## 2. 已做（第一阶段，只展示事实）

- Cellrix `enrichLatestProcess` 从 latest-trace 中 `extractUsage(evs)`，把 `assistant/usage` 存进 process 缓存。
- 在 latest Helix 消息末尾新增 `<details class="uusage">`：
  - 摘要：模型名、调用次数、合计 tokens、输入/输出总数；
  - 展开：每次调用 model、时间、合计、输入（缓存）、输出（思考）。
  - 多个 usage（工具链多轮）聚合，但说明是 N 次调用。
- 证轨新增顶层「模型用量」section（同样内容），不改思考/工具/记忆的独立展开状态。
- 旧事件没有 usage 时，没有该行（不伪造 0）。历史轮目前仅最近一轮会被 enrich（已有 process 机制限制）。

## 3. FlowModus 契约桥（下一阶段候选，未实现）

原则：FlowModus 不是网关、不存 key；它只返回**事实 + 路由裁决**；真正调用仍由 Anaphase/已配置凭证完成。
不要重新启用 M5 已退役的盲目转发。

### 3.1 事实归属

| 事实 | 唯一来源 |
|---|---|
| 实际用了哪个 model、prompt/completion/cached/reasoning tokens | Anaphase `assistant/usage`（上游响应） |
| 有哪些 supplier/model、tier、tags、capability、base_url、key_set | FlowModus registry（`/api/suppliers` / 将来的 contract） |
| 费率、额度、cost_usd、cost_per_ste | FlowModus rate card / cost（不能由 Cellrix 猜） |
| 用户选 auto 还是指定 model | Cellrix 设置 → Anaphase 会话级偏好 |
| API key | Tuck/本地 secrets，不进 Cellrix 或模型列表 |

### 3.2 契约形（候选）

在 FlowModus 增加只读 `GET /api/contract`（v1），把现有 status/suppliers 收成稳定版：
```
{ contract_version: 1,
  units: { token: "upstream token count", ste: "comparison only", cost: "USD|null" },
  models: [{ supplier_id, model_id, tier, verified, capabilities, tags,
             pricing: { currency, input, output, ... } | null }],
  default_route: "auto" | {...} }
```
模型选择建议放 Anaphase CAP（按 conversation/period 生效），候选：
```
action_id: set_model_preference
parameters: { mode: "auto" | "fixed", model: "agnes-2.5-flash" }
```
- auto：Anaphase 向 FlowModus 请求 route（FlowModus 需新增按 query/constraints 的 route 接口，不能用 `/api/status`
  空 prompt 的 "current" 冒充），用户确认后生效；
- fixed：验证该 model 在 catalog 存在且 Anaphase 有可用 endpoint/key；没有就显式失败，不回退假 auto。
- 改动生效范围：下一轮 or 当前会话？需先定；建议只影响下一轮，并在回答 usage 行里显示 actual model（response model 为准）。

### 3.3 不做的 / 待确认

- 不在本轮接入 FlowModus 网关或 provider 路由；当前 `serve` 未运行，也不凭注册表里存在的 model 假设可调用。
- 不做"全历史 usage 汇总"；需要把 `messages` anchor 映射到 period 的稳定关系（当前只有 latest-trace）。
- 不在 UI 展示 STE 作为费用；不把 cost 0 写成实际账单。
- 本地「调整」若未来包含增删 supplier，将直接复用 FlowModus 现有 `/api/suppliers` 契约，不新建第二份注册表。
