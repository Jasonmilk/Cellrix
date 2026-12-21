# db-agent 交付报告 · Cellrix 对话工作台 UI（P0–P4）

- 日期：2026-12-22
- 工作目录：`/Users/jason/Developer/Jasonmilk/Cellrix`
- 基线：`afda660`（`docs(ui): add db-agent implementation handoff and record missing backend stop action`）
- 状态：**实现到可 review**；等待人类做 code review、截图验收与 live 整合
- 施工单：[`../handoff/db-agent-conversation-ui-implementation.md`](../handoff/db-agent-conversation-ui-implementation.md)
- 裁决总表：[`../PLAN-conversation-ui-2026-12-22.md`](../PLAN-conversation-ui-2026-12-22.md)

## 1. 提交记录

```text
d44decb feat(ui): implement conversation workbench P0–P4
afda660 [large] docs(ui): add db-agent implementation handoff and record missing backend stop action
```

- `d44decb`：只包含 `cli/src/serve.rs`（内嵌页面 + 页面契约测试）。
- README / AGENTS / PLAN / 本报告与截图位于紧随其后的 docs 提交（`git log --oneline` 可查）；未混入其他改动，提交时 `git status` 只有本任务文件。

## 2. 修改文件

| 文件 | 说明 |
|---|---|
| `cli/src/serve.rs` | 重写内嵌对话工作台页面：P0 失败/队列状态机、P1 全高左栏 + 局部 Header + 响应式、P2 单卡 composer/自动长高/滚动跟随、P3 `--wb-*` 语义令牌与角色区分、P4 记忆回过程 + `本轮详情`；新增 5 个页面契约测试并更新 `llm_options_tests` 旧断言 |
| `README.md` | serve 段改为 composer 内模型选择 + 对话工作台说明；指针表新增 UI 方案/交接/结果报告与页面测试入口 |
| `README.zh-CN.md` | 重写为与英文版同构的简洁指针与指引；移除会腐徽章/计数/日期状态、旧 `web/tests` 命令、错误兄弟仓路径、旧配色与键位长表 |
| `AGENTS.md` | 增补对话工作台必读顺序、事实边界（无假 stop/cancel、不静默 steer、走查隔离）、页面模板约束与自检命令（含可用的脚本抽取命令） |
| `docs/PLAN-conversation-ui-2026-12-22.md` | 顶部状态更新为“人类已授权实现”并链到交接单/结果报告；修正两处仍写“未授权/不改 UI”的历史句 |
| `docs/reviews/db-agent-ui-result-2026-12-22.md` | 本报告 |
| `docs/reviews/assets/db-agent-ui-2026-12-22/*.png` | 最终隔离走查截图 9 张（见 §5） |

## 3. P0–P4 完成情况

| 阶段 | 状态 | 已交付 | 未完成 / 真实 blocker |
|---|---|---|---|
| **P0** 发送失败 & 队列语义 | **基本完成，含明确未做项** | 删除“下一轮”与 `steer_message` 路径；`queueBtn` 仅在 `sending && 输入非空` 显示“本轮结束后发送”，Enter 同义（IME `isComposing` 跳过，Shift+Enter 换行），`queueDraft` 上限 20，队列条目在 live 区带“排队 · 本轮结束后发送”标记，每轮结束自动发下一条；`runSend` 20s 超时、区分 timeout/network_error/send_failed/unreachable/undeclared_action；主按钮换态同步 `aria-label/title`（发送 / 发送中… / 重试发送）；失败保留草稿，消息区唯一 `role="alert"` 错误条（人话原因在前，草稿已保留，`重试发送`，折叠诊断 code/detail/recoverable/raw + `复制诊断`）；重试期间保留错误条，再次失败更新并保留，重试成功清除 | **真 stop/cancel 未做**：Anaphase action manifest 无 cancel/abort，不能伪造停止按钮（blocker：需 Anaphase 先补声明式 cancel action）。**真“重新生成并替换旧回答”未做**：后端无 retry/fork/rewind 语义（blocker）。**“重试上一条（保留旧回答）”未做**：本轮只做失败发送的 `重试发送`，不冒充新 turn 重发。`steer_message` 未保留独立入口（已完全移除，仅保留排队） |
| **P1** Shell / 布局 / 标题 | **完成** | `#app` 铺满视口 `grid-template-columns:280px minmax(0,1fr)`；全高左栏；主区局部 Header 显示会话标题（session name/首条 prompt/新对话）、状态 pill、窗口余量、轮次、主题；`≥1460` 宽屏 + 详情时保留轮次，`<1460` 详情打开隐藏轮次避免溢出；`<1200` 右详情改覆盖式 Sheet + scrim；`≤840` 左栏 off-canvas 抽屉（关闭态 `visibility:hidden`，有 `sideClose`）+ 单栏；焦点环/焦点归还/Esc 顺序完成；旧 `#process` 收进左栏底部调试折叠 | 无（未做真正的“轨迹”页，按裁决不在本轮范围） |
| **P2** Composer | **完成** | 合并为单卡 `#composer`：textarea + 工具行（模型下拉/自动模型摘要/`queueBtn`/`send`）+ `#queueHint`；删除旧 `#modelbar` 与 `#foot`；textarea 36px 起，10 行 248px，20 行封顶 344px 且 `overflow-y:auto`；`ResizeObserver` 同步 `scroll-padding-bottom = dockHeight + 24`（实测 354px / 450px）；关闭态 `#transcript` 不再有 `scroll-behavior:smooth`，用户上滑后重渲染不拉回底部，`#jumpLatest` 出现（“回到最新 ↓”/“正在生成 · 回到底部 ↓”），仅点击时平滑回底；模型菜单向上翻转、组选择走 `set_model_preference` 并提示“下一个 Turn 生效” | 无 |
| **P3** 语义 token 与样式 | **完成（含未决边界）** | 从 Lumtact candidate 值定义浅/暗 `--wb-*` 角色；旧 `--blue/--violet/--green/--red/--amber/--dim/--selected/--hover/--chip-*/--code-*` 语义角色已移除；页面源码无 `:hover` 子串，悬停统一 `[data-state='hover']` + `STATE_SEL`；link 仅 `a/button`；静态 `.hashtag` 为 span、深底胶囊、`cursor:default`；静态 `.tag` `cursor:default`；`.claimref` 为 button、mono + link 色 + 下划线 + `↗`，`::after` 扩到 49.1×44px 热区；代码块/行内代码用 `--wb-code-*`；状态 fg/bg 成对 + 图标/文本 | `0.5px/1px` 内容线与 Lumtact D-003 冲突**未决**，只做颜色映射并注释，**不宣称合规**；未改 Lumtract 的 candidate 状态/values |
| **P4** 记忆回过程 + 本轮详情 | **完成** | 过程摘要按真实计数动态生成（验证为“执行 1 次思考，输出 1 段文字，调用 1 次工具，检索记忆 2/3 条，系统备注 1 条，用户插话 1 条”）；展开过程有扁平 `记忆检索` 行（“实际注入 2 / 检索 3 条 · 未注入 1 条”），内部显示 `实际注入 2 条 · budget-dropped 未注入 1 条`，3 条 `details.memitem` 可展开全文（首条 810 字含长尾，不再 600 字截断），dropped 收进次级折叠 `details.memdropped`；删除 `turnContextHtml`/主会话“上下文注入”大块；旧“本轮详情”改名并显示 `本轮详情 · Turn <id>`，随选轮同步；详情保留上下文三泳道、Claim 卡片、模型用量、记忆检索/连接/组装读数、完整 trace JSON；宽屏互补面板不遮暗主区，窄屏 Sheet，关闭/Esc 归还焦点 | 无（未实现真正的“轨迹”时间线，按裁决不做） |

### 真实失败复现记录

- 环境：隔离 `127.0.0.1:50071`（`MOCK_CONVERSATION=1 ./target/debug/cellrix-cli serve --mode stdio --exec /tmp/cellrix-ui/mock-agent-stdio.sh --bind 127.0.0.1:50071 --anaphase-endpoint http://127.0.0.1:1 --refresh-ms 300`），未触碰 live 50050/50052/50061。
- `POST /api/action` 原始返回：

```json
{"action_id":"send_message","error":"本夹具走事件流（MOCK_EMIT!=action）：动作定稿未接线","ok":false,"recoverable":true}
```

- 浏览器实测：草稿保持“测试发送失败：保留草稿”，`[role="alert"]` 数量 1，主按钮变“重试发送”，诊断含 code/detail/recoverable/raw；重试再次失败后错误条仍保留；截图见 `assets/db-agent-ui-2026-12-22/failure-mock-agent.png`。
- 说明：live 历史那次失败在 `/api/state` 没有归因字段，本轮只报告该限制，未改后端。

## 4. 测试命令与原样结果

### 4.1 构建与 Rust 测试

```bash
cd /Users/jason/Developer/Jasonmilk/Cellrix
export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
cargo build -p cellrix-cli
# Finished `dev` profile [unoptimized + debuginfo] target(s)

cargo test -p cellrix-cli --bin cellrix-cli
```

```text
running 15 tests
test serve::llm_options_tests::text_detection_requires_explicit_text_and_no_nontext_modality ... ok
test serve::llm_options_tests::projects_only_text_models_and_keeps_unknown_capabilities_null ... ok
test serve::projection_note_tests::the_note_counts_empty_nodes_and_when_hidden_zones ... ok
test serve::tests::escaping_is_not_applied_to_the_state_text ... ok
test serve::tests::api_state_uses_the_conversation_field_and_its_watermark ... ok
test serve::tests::the_state_body_is_the_grid_text_verbatim ... ok
test slice_single_source_tests::one_slice_element_yields_one_canonical_node ... ok
test slice_content_shape_tests::a_slice_text_node_carries_its_body_under_the_text_key ... ok
test serve::llm_options_tests::picker_page_exposes_model_selector_and_window_copy ... ok
test serve::projection_note_tests::p2_composer_whole_card_scroll_follow_and_clearance_contract ... ok
test serve::projection_note_tests::conversation_workbench_shell_layout_and_responsive_contract ... ok
test serve::projection_note_tests::p3_wb_roles_semantic_distinctions_and_state_hooks ... ok
test serve::projection_note_tests::p4_memory_in_process_and_turn_detail_contract ... ok
test serve::projection_note_tests::p0_send_failure_queue_and_no_fake_stop_contract ... ok
test serve::projection_note_tests::webui_sessions_tree_is_lazy_and_default_closed ... ok

test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
```

`cargo test --all-features` **未全绿**，原样结果：

```text
failures:
    app_direct_reads_never_outgrow_the_sealed_baseline

test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p cellrix-cli --test isomorphism_no_fact_reads_in_the_paint_layer`
```

定向重跑该测试的 panic 原文：

```text
thread 'app_direct_reads_never_outgrow_the_sealed_baseline' (23465396) panicked at cli/tests/isomorphism_no_fact_reads_in_the_paint_layer.rs:81:5:
app.rs 的事实直读增加了（说明有绘制路径又绕回镜像）：["state.last_response(): 3 > 基线 2"]
```

归因：失败断言在 `ui/src/app.rs` 的事实直读计数（3 > 封存基线 2），本任务未修改 `ui/src/app.rs` 或任何 UI crate（提交仅含 `cli/src/serve.rs`），属于基线已有失败；未动无关文件，也未把它算作本轮绿。

其他检查：

```text
$ python3 ... # 从 serve.rs 的 let html = r##" ... "##; 抽 <script> 后 node --check /tmp/cellrix-page.js
node --check OK（脚本 77,307 字节；模板 113,566 字节）
role="alert" 出现次数：1（只在 renderSendErrorHtml）
页面模板：无 ":hover" 子串，无 "\"##" 终止序列，无 下一轮 / steer_message / turnContextHtml / 上下文注入 / 旧 --blue 等语义变量
```

补充：`cargo fmt --all -- --check` 在基线即失败（`cli/src/main.rs` 与 `cli/src/serve.rs` 原文件存在 44 处 rustfmt 差异）；本轮新增测试块已单独 rustfmt 对齐，未格式化无关基线代码。`node tools/adr_anchor.js` 的 19 行锚点全部 PASS，但提示 `DECLARED STALE: live-only: 1`（未改 ADR，也未执行 `--refresh`，避免混入跨仓锁差异）。

### 4.2 浏览器与行为走查

工具：临时 Chrome（独立 `--user-data-dir`、`--remote-debugging-port=0`，脚本 `/tmp/cellrix-ui/cdp_driver.mjs`），页面来自隔离 50071 的内嵌页面；fixture 为 `/tmp/cellrix-ui/fixture.mjs`（合成数据，非 live）。均为临时脚本，未进仓库。

| 脚本 | 关键原样读数 / 结果 |
|---|---|
| `test_queue_emb.mjs` | 发送中主按钮“发送中… / disabled:true”；空输入 queue 隐藏；有内容时出现“本轮结束后发送”与说明；Enter 与按钮均入队；释放 pending 后顺序发 3 条，`actions:["send_message","send_message","send_message"]`，`steerCount:0`，最终 10 条消息；`exceptions undefined` |
| `test_scroll.mjs`（1440×600） | 初始 `sh:871 ch:428 max:443 top:443`；`scrollTop=0` 后重新 `renderMessages`：`top:0 jumpHidden:false jumpText:"回到最新 ↓"`；生成中：`top:0 jumpHidden:false jumpText:"正在生成 · 回到底部 ↓"`；再重渲染仍 `top:0`；点击 jump 后 `dist:0 jumpHidden:true` |
| `test_grow.mjs` | 空 textarea 高 36px；20 行时 `h20:344 ov20:"auto" dock:426 pad:"450px"`；清空后 `after:36 padAfter:"142px"` |
| `test_detail.mjs` / `audit_final.mjs` | 1440 详情：`panel {"x":1037,"w":403}`，`chatW:757`，`scrim:"none"`，`role:"complementary"`，`modal:null`，focus `detailClose`，title `本轮详情 · Turn run-demo-0001-p0001`；切到 p2 同步标题/meta；关闭后焦点回 `.tracebtn`。1100：fixed 520px Sheet、`scrim:"block"`、`role:"dialog" aria-modal=true`，Esc 关闭后焦点回 p1 tracebtn |
| `test_fixture_failure.mjs` | fail 模式：草稿保留、alert=1、按钮重试、诊断含 code/detail/recoverable/raw；重试仍 fail 时 alert 保持；切 ok 并释放 pending 后成功清 alert；network 模式显示“连接不上 Cellrix 服务（网络请求失败）”，raw 含 `network_error` |
| `test_failure.mjs`（50071 真实 mock-agent） | `after fail`: draft `测试发送失败：保留草稿`，`btn:"重试发送"`，`alertCount:1`，raw 为 §3 的原始 JSON；`after retry`: `alert:true, draft 保留, btn:"重试发送"` |
| `audit_final.mjs` | 模型菜单 6 项、向上翻转；选组触发 `set_model_preference` 且 note 显示“下一个 Turn 生效（当前 Turn 不受影响）”；P4 摘要/记忆行/3 个 memitem/长正文 810/dropped 折叠全部符合；主题切换 light/dark 背景与 link 色均变化；`exceptions undefined` |
| `measure_targets.mjs` / `measure_inline.mjs` | 见 §5 热区读数 |

## 5. 截图与 key computed style 读数

截图均在 `docs/reviews/assets/db-agent-ui-2026-12-22/`（隔离 50071 + 合成 fixture；`failure-mock-agent.png` 为 50071 真实 mock-agent 失败态）：

- `1680.png` · `1440.png` · `1200.png` · `840.png` · `840-drawer.png` · `390.png`
- `1440-detail.png`（宽屏互补详情）· `1100-detail-sheet.png`（窄屏 Sheet）
- `failure-mock-agent.png`（真实发送失败 + 重试条）

> 截图环境：`serve` 内嵌页面（50071），fixture 展开根会话/过程/记忆检索；深色主题。

关键计算样式/几何读数（1440×900 为主，除非另注）：

```json
{
  "viewport 1680/1440/1200/1100": {"docSW==vw": true, "side": {"x":0,"w":280}, "composer": {"1440":792,"1100":772}, "proseW":680, "codeW":760, "colW":760, "pLH":"24.08px"},
  "viewport 840": {"docSW==vw": true, "sideVis":"hidden", "sideToggle":"flex", "composerW":792, "drawerCloseFocus":"sideClose", "closeReturnsFocus":"sideToggle"},
  "viewport 390": {"docSW==vw": true, "composerW":374, "proseW":347, "codeW":366},
  "computed": {"bodyFS":"14px", "linkColor_dark":"rgb(109, 183, 217)", "hashtagBg_dark":"rgb(16, 16, 16)", "hashtagCursor":"default", "codeFont":"ui-monospace, SFMono-Regular, Menlo, Consolas, monospace"},
  "targets": {"send":"72x44", "modelSummary":"53x44", "theme":"60x44", "newchat":"255x44", "turn":"247x52", "traceBtn":"60x44", "lodeRefresh":"46x44", "claimrefVisual":"41x24", "claimrefPseudo":{"inset":"-10px -4px","height":"44px","width":"49.125px"}},
  "processRows": {"turnprocSummary":33, "pline":24, "memretrieval":24, "memitemSummary":"63（长摘录换行）"},
  "hitMin": "--hit-min:44px；.inlineAction 声明 min-height:var(--hit-min)"
}
```

说明：

- `modelSummary` 展开/收起态宽度会随摘要文字变化，高度实测 44px；`newchat`/`lodeRefresh` 在详情打开时元素不在同一 DOM 分支，数值取前一轮 `audit_final.mjs` 的同页读数。
- 44px 规则与 DSH 过程行的 feature-local 边界：`turnproc` 摘要 33px、`pline`/`memretrieval` 行 24px 保留为 feature-local（按裁决只留在组件内，不升全局 token）；`claimref` 视觉 24px，用 `::after` 扩到约 49×44px 热区；`memitem` summary 高度随摘录内容变化（实测 63px）。
- 0.5px/1px 内容线只映射到 `--wb-border-*` 颜色，未改宽度、未宣称符合 D-003。

## 6. 未验证 / 风险清单（不夸绿）

1. **真 stop/cancel 不存在**：后端无 action，本轮没有实现也没有伪造停止按钮；需要 Anaphase 先补声明式 cancel action。
2. **真重新生成 / 重试上一条未做**：后端无 retry/fork/rewind；仅实现失败发送的 `重试发送`（保留草稿），未实现“把同一 prompt 作为新 turn 重发并保留旧回答”。
3. `steer_message`：已从页面完全移除（不静默调用），没有做单独的“立即插话”入口；未来若需要必须先有独立显式入口与后果说明。
4. **20s 超时分支未真实等待验证**：`fetchWithTimeout(20000)` 的 timeout 错误映射只做代码审查；浏览器实测覆盖了服务端 `ok:false` 与 `network_error` 两类失败。`queueDraft` 上限 20 条未做浏览器压力测试（实测排 2 条 + 顺序发送 3 条）。
5. **读屏器实测未做**：保留了 `#messages role="log" aria-live="polite"`，全页唯一 `role="alert"` 在错误条；但 `renderMessages`/`renderLive` 整块重写 innerHTML 是否导致常见读屏器重播未用真实读屏器验证，作为残余风险留给后续。
6. **历史 live 失败无法归因**：`/api/state` 没有失败字段；只在隔离 50071 复现并记录了原始 `/api/action` 返回，未改 Anaphase/Cellrix 后端。
7. **未碰 live 栈**：未重启/写入 50050 / 50052 / 50061，未运行 `up`，未写 live DB；未做 live 整合（留给人类）。走查只使用隔离 50071 与临时 Chrome profile。
8. **未改 Lumtract**：本轮只消费其 candidate token 值，未改 token/不声称其测试或三闸为绿。
9. **基线既有失败**：`cargo test --all-features` 在 `isomorphism_no_fact_reads_in_the_paint_layer::app_direct_reads_never_outgrow_the_sealed_baseline` 失败（`ui/src/app.rs` 未改）；`cargo fmt --all -- --check` 在基线即有差异；均未顺手修改无关文件。

## 7. 交接单 §5 对照

- [x] 1. 提交 hash（`d44decb`；docs 提交见 `git log`）
- [x] 2. 修改文件列表 + 说明（§2）
- [x] 3. P0–P4 完成/未完成 + blocker（§3）
- [x] 4. 测试命令与原样结果（§4，含失败原文）
- [x] 5. 截图路径 + key computed style（§5）
- [x] 6. 未验证/风险清单（§6）
- [x] 7. 同样摘要写入本文件