# ADR-0051: 模型选择的消费侧接线（契约桥 + CAP 偏好动作 + 窗口读数）

- **状态**: Accepted
- **日期**: 2026-12-21
- **相关**: `anaphase-helix:ADR-0056`、`flowmodus:ADR-0109`
- **增补（2027-01-02）**: FlowModus M4 后，`GET /api/llm-options` 改读公共投影 `GET /api/projection`
  （内嵌契约 + 非秘密连接阶段）；见 `ADR-0052`。

## 背景

FlowModus 已提供只读契约 `GET /api/contract` 与纯裁决 `POST /api/route`；Anaphase 已提供
`set_model_preference` CAP action 并按 conversation root 持久化偏好。Cellrix 需要在面板里让用户选择
「默认（当前配置的模型）/ 自动 / 指定模型 / 偏好组」，并把真实模型的窗口余额显示出来。
Cellrix 不是网关、不持有供应商 key、不直接调用供应商，也不自行计算剩余额度。

## 决策

1. **Cellrix 后端做唯一契约桥**：`GET /api/llm-options` 由 Cellrix `serve` 后端读取
   FlowModus `GET /api/contract`（端点来源优先级：`ANAPHASE_FLOWMODUS_CONTRACT_ENDPOINT` →
   `FLOWMODUS_CONTRACT_ENDPOINT` → Anaphase config 的 `flowmodus_contract_endpoint`），
   只投影**纯文本模型**（`capability_tags` 含 `modality:text` 且不含其它 `modality:*`；或
   `capabilities.modalities` 仅 `text`）与 `routing_groups`（id/display_name/description）。
   能力未知保持 `null`（绝不填 0）；不返回 key、secret、registry 路径或 FlowModus 内部 URL。
   FlowModus 不可达时返回 `{ok:false,error:"flowmodus_unreachable: ...",models:[],routing_groups:[]}`，
   由 UI 明确显示不可用。
2. **选择只通过 Anaphase CAP 落地**：选择变化 POST `/api/action`
   `{action_id:"set_model_preference", parameters:{mode, supplier_id?, model_id?, group_id?, conversation_id?}}`；
   `mode = default|auto|manual|group`，语义与错误由 Anaphase 决定并原样显示（不静默 fallback）。
   `/api/action` 解析 `cellrix_protocol::ActionResponse`：Success → `{ok:true,message}`；
   Failure → `{ok:false,error,recoverable}`。
3. **UI 语义**：选择栏位于工作区与输入框之间；保存成功提示「下一个 Turn 生效」，当前 Turn 不换模型。
   `renderModelBar` 展示已保存偏好（`model_preference` + updated_at）、下游实际模型
   （`active_model` supplier/model/policy）、窗口/输出预留/剩余（来自快照 `context_budget` 的
   `model_window_tokens/model_output_reserve_tokens/model_remaining_tokens`）；窗口未知显示「窗口未知」。
   保存后的短暂 pending 值防止旧快照回跳。
4. **恢复**：偏好事实只在 Anaphase 磁盘（按 conversation root）；页面刷新/Anaphase 重启后，
   重新选中该经历（`resume_session`）即可从快照读回；Cellrix 不存第二份选择事实。
5. **窗口口径**：显示的是 Anaphase 计算的 `context_window - 估算输入 - max_output_tokens 预留`，
   与 32K `context_envelope_tokens` 工作预算分开显示；不冒充供应商账单。

## 后果

- 不新增 provider 转发/网关、不储存 key、不保存当前选择到 registry/contract；
- FlowModus 不可用或选择不合法时，面板显示具名错误；已有固定模型配置在未设置偏好时保持原行为；
- 回退：删除 `#modelbar` 与 `/api/llm-options` 即可；Anaphase 偏好清除用 `mode:"default"`。
