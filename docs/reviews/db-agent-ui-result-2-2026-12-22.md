# Cellrix 对话工作台剩余任务（R1–R4）交付报告 — db-agent · 2026-12-22

工作目录：`/Users/jason/Developer/Jasonmilk/Cellrix`
开工基线：`7a4c4b4`（`docs(ui): add remaining db-agent tasks after lead review`）
交回：lead 做最终 review、截图验收与 live 复验。**未触碰 live 50050/50052/50061、live DB 或用户窗口。**

## Commit 一览

| 项 | 仓库 | commit | 说明 |
|---|---|---|---|
| R1 | Cellrix | `b29a730` | `feat(ui): add retry-last new-turn action with busy guard` |
| R2 | Cellrix | `885f385` | `test(ui): verify R2 timeout, queue bounds, and live-region behavior` |
| R3 | Lumtract | `c84d2c7` | `chore(derivations): fork lumtract 1.3.0 snapshot for workbench tokens` |
| R4 | Cellrix | `dcba733` | `test: repair four all-features baseline red tests without product changes` |
| 报告/证据 | Cellrix | 本文件所在 commit | `docs(ui): record R1–R4 delivery and verification` |

---

## R1 · 实现「重试上一条」新 turn 动作 — 已完成

### 改动文件
- `cli/src/serve.rs`：
  - 新增 `lastSettledPair(v)`：仅当 `messages.items` 最后一条是 `helix`、紧邻前一条是 `driver` 且 `text.trim()` 非空时返回 `{prompt, answer}`；否则返回 `null`。
  - 新增 `retryLastHtml(v)`：仅渲染在**最后一条已完成的 Helix 回答**旁；原生 `<button type="button" class="retryLast" data-retry-last>`，文字 `重试上一条`，`aria-label`/`title` 明确写「把上一条提问作为新一轮重新发送，旧回答保留」，不使用「重新生成」措辞。
  - 新增 `retryLastTurn()` / `bindRetryLastUi()`：点击走 `runSend(pair.prompt)`，复用现有 `POST /api/action`，请求体仍是 `{"action_id":"send_message","parameters":{"message":text}}`；不删改旧消息，不假装 fork/rewind，不改 `/api/action` shape 或 Anaphase。
  - 忙态守卫：`sending || sendQueue.length>0` 时按钮 `disabled`，并且 `retryLastTurn()` 内部再次 if guard，不绕过队列直发；发送成功结束后的收尾路径补一次 `renderMessages(lastState)`，让按钮在发送结束后恢复可用。
  - 样式使用 `--wb-*` token（无新增硬编码 hex，无 `:hover` 子串，悬停走 `[data-state='hover']`）；`.retryLast` `min-height:var(--hit-min)`（44px 实际热区）。
- 新增页面契约测试 `serve::projection_note_tests::p1_retry_last_is_single_new_turn_with_busy_guard_contract`（校验仅最后已结算回答出现、原生按钮语义、忙态禁用与 handler guard、新 turn 复用 `send_message`、44px/状态钩子、发送完成后重渲染）。

### 验证（原样输出 / 证据）
- `cargo build -p cellrix-cli`：`Finished dev profile ...`
- `node --check /tmp/cellrix-page.js`：exit 0（模板无 `:hover`、无 `"##`）。
- `cargo test -p cellrix-cli --bin cellrix-cli`：
  `test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`
- 隔离浏览器行为测试（临时脚本 `/tmp/cellrix-ui/test_retry_last.mjs`，输出已留档 `docs/reviews/assets/db-agent-ui-2026-12-22/r1-behavior.log`），原始输出：
  - `INIT {"count":1,"text":"重试上一条","aria":"重试上一条：把上一条提问作为新一轮重新发送，旧回答保留","tag":"BUTTON","type":"button","disabled":false,"inLast":true,"h":44,"w":86,"msgCount":4,"oldReply":true}`
  - `BUSY {"bodies":[{"action_id":"send_message","parameters":{"message":"再补充一下熵与信息的关系。"}}],"log":["send_message"],"btnDisabled":true,...,"hasOldReply":true,"hasOldDriver":true,...,"sendDisabled":true}`
  - `BUSY_GUARD {"bodies":1,"log":1}`（忙时重复 click / 合成 click / Enter 未产生第二次发送）
  - `DONE {"msgCount":6,"retryCount":1,"retryInLast":true,"actions":["send_message"],"hasOldReply":true,"hasNewReply":true,"firstReplyStill":true,...}`
  - 负例：`NEG no_prompt_after_answer 0`、`NEG empty_driver 0`、`NEG only_helix 0`、`NEG no_pair_order 0`
  - `EXCEPTIONS []`

### 截图（1440 / 1680）
- `docs/reviews/assets/db-agent-ui-2026-12-22/r1-retry-last-1440.png`（1440×900，空闲时按钮）
- `docs/reviews/assets/db-agent-ui-2026-12-22/r1-retry-last-busy-1680.png`（1680×1000，发送中禁用）
- `docs/reviews/assets/db-agent-ui-2026-12-22/r1-retry-last-after-1680.png`（1680×1000，新 turn 追加后，旧回答仍在）

---

## R2 · 边界实测（20s 超时 / 队列上限 / a11y）— 已完成

### 改动文件
- `cli/src/serve.rs`：新增契约测试 `p0_r2_failure_modes_queue_cap_and_polite_live_contract`（三种失败码、队列上限/失败保留/只在成功后推进、失败草稿恢复、polite log/单 role=alert/无 assertive）。
- 新增可重复行为测试 harness（随仓库保留）：
  - `docs/reviews/assets/db-agent-ui-2026-12-22/r2-harness/test_r2.mjs`（从 `cli/src/serve.rs` 抽取真实页面模板 + fixture 拦截 `/api/*` + Chromium CDP）
  - `.../r2-harness/cdp_driver.mjs`、`.../r2-harness/fixture.mjs`
  - `.../r2-harness/r2-behavior.log`（完整原始输出）、`.../r2-harness/r2-behavior.json`（结构化结果）
- 重复命令：
  `node docs/reviews/assets/db-agent-ui-2026-12-22/r2-harness/test_r2.mjs`

### 结果（全部 PASS；原始日志见 `r2-harness/r2-behavior.log`）
- **20s timeout 实测**：`__actionMode='hang'` 让 `/api/action` 挂起并尊重 `AbortController.signal`。
  - `A3_TIMEOUT {"elapsedMs":20082,"code":"timeout","detail":"AbortError: The operation was aborted.","inp":"超时草稿C",...,"note":"发送失败：网络请求超时，消息没有确认送达","retryBtn":true}`
  - 三种错误码区分：`ok:false → send_failed`、网络 reject → `network_error`、AbortError → `timeout`；各自草稿保留、诊断 `code:` 正确、重试发送同一文本成功；失败重试期间再次失败也不清空对应草稿。
- **20 条队列上限**：
  - 发送中排队 20 条成功；第 21 条被拒：`B1_FULL {"n":20,"note":"队列已满（最多 20 条）","inp":"排队-21","log":["send_message"],"bodies":["队列首条"]}`（保留未入队草稿，不绕过在途发送）。
  - 首条完成后下一条按序开始：`B1_NEXT {"n":19,"body":"排队-1","inp":"排队-21"}`；腾出空位后可补位（队列回到 20）。
  - 全量排空：`B1_DONE {"count":22,"orderOk":true,"logCount":22,"msgs":48,"queue":0,"sending":false}`；22 次 `send_message` 严格按序、无重复，48 条 DOM 消息。
- **失败时队列保留**：
  - `B2_FAIL {"bodies":["失败链-首条","失败链-A"],"log":["send_message","send_message"],"queue":["失败链-B"],"inp":"失败链-A","note":"发送失败；已排队 1 条尚未发送","code":"send_failed","msgs":6,...}`
  - 失败时未越界发送 B；显式点 `重试发送` 后顺序为 A(retry) → B：`["失败链-首条","失败链-A","失败链-A","失败链-B"]`，`B2_DONE {"msgs":10,...,"hasA":true,"hasB":true}`，无成功路径重复发送。
- **a11y / live region 检查**：
  - `C_ATTRS {"messages":{"role":"log","live":"polite","relevant":"additions text","atomic":null},"live":{"role":null,"live":"polite","atomic":null},"assertive":0}`
  - Chromium AX tree：`[{"role":"log","props":{"live":"polite","atomic":false,"relevant":"additions text"}},{"role":"generic","props":{"live":"polite","atomic":false,...}},{"role":"alert","props":{"live":"assertive","atomic":true,...}}]`
  - DOM mutation：
    - `C_STREAM_MUT`：5 个流式 delta 触发 `#live` 5 次 `childList`（每次 remove 1 / add 1，整块 innerHTML 重写）；同一窗口 `#messages` 还观察到 1 次重写（tick 同步 localEcho）。
    - `C_SETTLE_MUT`：结算时 `#messages` 4 次 childList 整块重写（每次移除/新增整段子节点）。
    - `C_ALERT_RERENDER {"replaced":true,"alertCount":1,"mutations":2}`：每次 `renderMessages` 会替换 `role="alert"` 节点（虽然同时刻 DOM 中仍只有 1 个）。
  - **结论与限制**：没有真实读屏器环境，无法验证实际语音播报；以上只能证明 DOM/AX 结构。当前整块重写模式存在读屏重复播报风险（候选），**如实记为 unverified**。建议后续改为只追加新消息/流式只更新文本节点，静态历史移出 live 区域，错误条复用同一节点只改文字，并用 VoiceOver/NVDA 复验。

### 截图（1440×900）
- `docs/reviews/assets/db-agent-ui-2026-12-22/r2-error-ok-false-1440.png`
- `docs/reviews/assets/db-agent-ui-2026-12-22/r2-queue-full-1440.png`
- `docs/reviews/assets/db-agent-ui-2026-12-22/r2-timeout-error-1440.png`

---

## R3 · Lumtract 快照漂移收尾 — 已完成

### 改动文件（仅在 Lumtract 仓库，未改 Cellrix UI）
- `derivations/lumtract@1.2.0+2026-12-20.json`：仅把 `status` 从 `active` 改为 `superseded`（旧快照其余不可变）。
- `derivations/lumtract@1.3.0+2026-12-22.json`：按 `npm run derive:fork -- lumtract@1.2.0+2026-12-20 --version 1.3.0 --date 2026-12-22` 派生；新快照新增 `candidate_inputs` 记录 `a15dd77` 的 `--wb-*` 对话工作台语义角色层（source / token_source / css / status=`candidate`），并在 `revisit_on` 加待人类评审条目；**没有修改 `decisions` / `purpose` / `tokens`，没有自批 candidate→active，没有填写任何 `signed_by` / `signed_at`**。
- `derivations/INDEX.json`：1.2.0 → superseded，追加 1.3.0 条目，`updated_at` → 2026-12-22。

说明：`derive` 脚本的 DTCG 生成仍按既有 `GROUP_ORDER`（wave/hit/edge/dur/tier/sp/radius）产出，`workbench` 导出仅作为 `candidate_inputs` 记录，不擅自改 derive 脚本或把候选层写成 active 裁决；其 `--wb-*` 值/候选状态未动。

### 验证（原样输出，完整日志留档 `docs/reviews/assets/db-agent-ui-2026-12-22/r3-logs/`）
- fork 前 `npm run derive:check`（失败，exit 1）：
  ```
  ✗ lumtract@1.2.0+2026-12-20  漂移（2 处）
      - hash web-viewer/src/design/tokens.ts：源文件已变
      - hash web-viewer/src/design/lumtact-tokens.css：源文件已变
  ```
- `npm run derive:fork ...`：
  ```
  ✓ 已派生 lumtract@1.3.0+2026-12-22
    lumtract@1.2.0+2026-12-20 → superseded；INDEX 已新增条目
  ```
- fork 后 `npm run derive:check`：
  ```
  · lumtract@1.0.0+2026-12-20  superseded（历史快照，不参与当前漂移检查）
  · lumtract@1.1.0+2026-12-20  superseded（历史快照，不参与当前漂移检查）
  · lumtract@1.2.0+2026-12-20  superseded（历史快照，不参与当前漂移检查）
  ✓ lumtract@1.3.0+2026-12-22  与当前文档 / tokens 一致
  ```
- `npm run verify`（exit 0，raw 摘要）：
  ```
    钻石/钢铁  209/209 通过  ✓
    工程阈值  11/11 通过  ✓
    全部通过：220 / 220
    ⚠ 本校验【尚未固化】—— 项目未冻结，阈值仍可质疑。
  ```
- `npm test`（exit 0，raw 摘要）：
  ```
   Test Files  6 passed (6)
        Tests  73 passed (73)
  ```
- `npm run build`（exit 0）：`✓ Compiled successfully in 2.5s` / `Finished TypeScript in 3.1s` / `✓ Generating static pages using 6 workers (5/5)`。
- `cd dag-generator && cargo run --release`（加 rustup PATH 后 exit 0）：`📊 Total files scanned: 30` / `📊 Nodes generated: 30` / `✅ Manifest generated: ../web-viewer/public/dag-manifest.json`（未产生 manifest diff）。
  - 备注：第一次直接执行因当前 shell 无 `cargo` PATH 得 exit 127（`cargo: command not found`），加 `/opt/homebrew/opt/rustup/bin` 后成功；`dag.log` 保存的是成功运行输出。
- 口径说明：交接单写「当前 208/209，不能写成全绿」；本次 R3 后本机原始输出实际为 verify 220/220、vitest 73/73、build/dag exit 0，已按原样留档且不掩盖 R3 前 `derive:check` 的红（2 处 hash 漂移）。若 lead 环境仍有 208/209，以那份原始日志为准。

---

## R4 · all-features 基线红（分开诊断与修复）— 已完成（仅测试，不改产品行为/契约）

**先纠正上一份报告**：上一份写「all-features 只有一条红」是 fail-fast 只显示第一条造成的误报；lead 用 `--no-fail-fast` 在 `afda660` 与当前见到 **4 条**基线红，并且 lead 记录全量运行 20 分钟超时（exit 124）。本轮**不把 all-features 未全绿写成 UI 全绿**。

### 改动文件（均 `cli/tests/`，测试判据/扫描器修正，无产品代码变化）
1. `cli/tests/isomorphism_no_fact_reads_in_the_paint_layer.rs`
   - 原因：`app.rs` 在 `2e7890db`（2026-12-19）事件循环收到 action 响应后新增一处 `self.state.last_response()` 读取（行 877）来判断是否关闭 lifecycles；这是更新路径，不是绘制路径，但 `APP_BASELINE` 仍是 2，出现 `state.last_response(): 3 > 基线 2`。
   - 修复：基线 2 → 3，并写清 `2e7890db` 的更新路径理由；绘制层仍由 `[widgets](...)` 和 gateway 正向测试守住，不改变产品逻辑。
2. `cli/tests/no_byte_slices_on_text.rs`
   - 原因：扫描器误扫 `cli/src/serve.rs` 内嵌页面 `<script>` 的 raw string；命中的 7 行全部是 JS 数组展开 `[...x]`（如 `[...groups.values()]`、`[...document.querySelectorAll(...)]`、`[...rest]`、`[...j.events]`），不是 Rust 文本字节切片。
   - 修复：`range_hits` 忽略以 `...` 开头的方括号区间（Rust 索引区间不存在合法 `[a...b]` 形态），并加反样本自测 `const a = [...xs];` 不命中；不放宽真实 Rust 文本切片检查，也不整文件豁免 serve.rs。
3. `cli/tests/serve_is_loopback_read_only.rs` — `the_state_route_serves_the_same_rows_as_the_grid_and_nothing_else`
   - 原因：旧断言期望页面包含 `界面（半成品）`、`既有动作桥`、`id=st`、`chat:unprojected`；P1–P4 已把页面演进为对话工作台，这些旧页面文案/DOM id 不再存在（原始 panic：`cli/tests/serve_is_loopback_read_only.rs:142:5: 页面要自报性质（半成品）`）。
   - 修复：改为当前工作台页面契约标记（`<title>Cellrix</title>`、`id="composer"`、`id="messages"`、`id="pill"`、`messages.unprojected`/`尚未投影`），同时保留 `/state` 投影同源、`/action` 404、POST 非 200、Host/回环限制等既有硬约束。
4. `cli/tests/serve_is_loopback_read_only.rs` — `declared_action_reaches_the_agent_and_honours_its_reply`
   - 原因：旧断言取 `v["response"]` 字符串并找 `Success`；当前 `POST /api/action` 实际 JSON 为 `{"action_id":"send_message","message":"Action 'send_message' executed successfully · message=hi","ok":true}`（原始 panic：`agent 侧必须真收到并回 Success...：{"action_id":"send_message","message":"Action 'send_message' executed successfully · message=hi","ok":true}`）。
   - 修复：改为断言 `ok=true`、`action_id=send_message`、`message` 包含 `executed successfully` 与 `message=hi`，仍验证 agent 真收到参数并成功响应。

### 验证（原样输出）
- 修复前 targeted 复现（各失败）：
  - `app_direct_reads_never_outgrow_the_sealed_baseline`：`app.rs 的事实直读增加了（说明有绘制路径又绕回镜像）：["state.last_response(): 3 > 基线 2"]`
  - `no_byte_slices_on_text_in_production_code`：列出上述 `serve.rs` 7 行 JS 展开误报
  - `the_state_route_serves_the_same_rows_as_the_grid_and_nothing_else`：`页面要自报性质（半成品）`
  - `declared_action_reaches_the_agent_and_honours_its_reply`：`agent 侧必须真收到并回 Success...`（实际 JSON 如上）
- 修复后 `cargo test --all-features --test isomorphism_no_fact_reads_in_the_paint_layer --test no_byte_slices_on_text --test serve_is_loopback_read_only`：
  ```
  isomorphism...: test result: ok. 4 passed; 0 failed
  no_byte_slices...: test result: ok. 3 passed; 0 failed
  serve_is_loopback_read_only: test result: ok. 12 passed; 0 failed
  ```
- `cargo test -p cellrix-cli --bin cellrix-cli`：
  `test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`
- **未验证/边界**：本轮没有重跑完整 `cargo test --all-features --no-fail-fast` 到结束（lead 已记录该全量运行 20 分钟超时 exit 124）；因此只能说这 4 条基线红已按测试判据安全修复且 targeted 全绿，**不等于 all-features 全量全绿**。若全量仍有其他慢/挂用例，需另开任务定位。

---

## 未验证 / 风险清单

1. **a11y 未真读屏器验证**：`#messages` 整块 `innerHTML` 重写、`#live` 每个流式帧整块重写、错误 alert 节点重渲染替换，可能造成读屏重复播报；AX/DOM mutation 证据见上，建议后续改 append-only/独立播报节点并用 VoiceOver/NVDA 实测。
2. **R1 语义边界**：`重试上一条` 是「新一轮发送同一 prompt」，不取消/覆盖旧回答；Anaphase 无 cancel/rewind/fork action，所以不提供真重新生成替换或 stop。
3. **客户端 20s 超时**：超时只中止浏览器侧 `fetch` 等待；若服务端/Anaphase 的首次 action 稍后仍完成，用户再点重试可能形成两个 turn；当前架构无取消接口，需 lead 知悉。
4. **Lumtract candidate 记录**：`--wb-*` 语义层未进入快照 DTCG `tokens`（只记 `candidate_inputs`），未自批 candidate→active，也未改任何人类签署字段；是否需要扩展 derive 脚本纳入 workbench 组，留给人类评审。
5. **all-features 全量**：4 条基线红已修，但全量 all-features 未在本轮跑完（lead 记录 20min exit 124），不能宣称全量绿。
6. 未修改 `README.zh-CN.md`，未重建 `AGENTS.md`，未触碰 live 50050/50052/50061。
