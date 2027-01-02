# ADR-0052: 模型桥改读 FlowModus 公共投影（与独立客户端/自动化入口同一事实源）

- **状态**: Accepted
- **日期**: 2027-01-02
- **相关**: `flowmodus:ADR-0111`、`flowmodus:ADR-0115`、`ADR-0051`

## 背景

FlowModus M4 提供独立公共投影 `GET /api/projection`（`projection_version: 1`），其中原样嵌入
与 `GET /api/contract` 同体的 `contract`，并分开列出每个供应商的五阶段（目录可用、授权完成、
模型发现、模型启用、消费者可调用）与非秘密连接方式/会话。独立薄客户端、自动化 Agent 与
Cellrix 都应消费同一份读模型，避免各自拼事实或把「已授权」误报成「可调用」。

## 决策

1. **Cellrix 后端唯一读面改为 `GET /api/projection`**：`transport::flowmodus_client::fetch_projection`
   取投影，`fetch_contract` 仅从投影的 `contract` 字段取契约（兼容旧调用者）。
   端点配置沿用 `ADR-0051` 的三个来源，不改环境变量名。
2. **`/api/llm-options` 投影适配**：模型与偏好组仍由 `contract` 派生（只给纯文本模型、能力未知保持
   `null`）；额外输出 `suppliers[]` 的**非秘密**阶段字段：`supplier_id`、`connection_state`、
   `directory_available`、`authentication_completed`、`models_discovered`、`models_enabled`、
   `consumer_callable`。`consumer_callable` 原样保留（v1 为 `null`），不由 `authorized` 推断。
   失败时返回 `{ok:false,error,models:[],routing_groups:[],suppliers:[]}`。
3. **UI 只做诚实的状态后缀**：指定模型分组标题追加连接状态文字（如「已认证（仅授权）」），
   不显示供应商专属分支、不暗示可调用、不展示密钥或 FlowModus 内部 URL。
4. **边界不变**：浏览器不直连 FlowModus；Cellrix 不持有供应商 key、不做网关、不计算额度；
   FlowModus 仍是模型事实与连接阶段的单源。

## 后果

- Cellrix 与独立客户端、自动化入口读取同一公共投影，减少契约漂移；
- 旧 `/api/contract` 仍由 FlowModus 保留，Cellrix 侧不再直接请求它；
- 回退：`llm_options_from_projection` 可改回只取 `contract`，或恢复 `fetch_contract` 直连
  `/api/contract`；不影响 Anaphase CAP 偏好落地路径。
