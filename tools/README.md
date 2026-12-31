# `tools/` 清单（**事实单源**：这个目录里有什么、各自是什么身份）

由 `docs/PLAN-interactive-surface.md` I.61/I.70 的读数量出；**完整性由判据守着**：
`cli/tests/tools_inventory_is_complete.rs` —— 目录里出现清单外的文件 ⇒ 红。

| 文件 | 类别 | 自测 | 已接线 | 处置/说明 |
|---|---|---|---|---|
| `UPSTREAM.sha256` | data | — | 否 | 数据（上游指纹），不判断 |
| `accept_all.sh` | 读数/探针 | — | 否 | 一次性验收驱动（口径已写在文件头：夹具绿≠当轮通过） |
| `adr_anchor.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `approval_ui_probe.js` | 读数/探针 | — | 否 | 人跑交互探针（真实 `serve` + `live-agent` + Chrome headless；用法见文件头） |
| `agui_conformance.js` | 门(已接线/无自测) | — | 是 | 探针·未接线（待裁） |
| `cellrix_dag_verify.py` | 门(已接线/无自测) | — | 是 | 门（CI/gates 调用） |
| `cellrix_logic_verify.py` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `cellrix_mutants.py` | 可红·未接线 | — | 否 | 变异枚举探针（一次性） |
| `cellrix_mutate_artifacts.py` | 门(已接线/无自测) | — | 是 | 变异产物校验（CI 接线） |
| `check_upstream.sh` | 可红·未接线 | — | 否 | 探针：报当前上游指向（不判断） |
| `d1_d2_check.js` | 门(已接线/无自测) | — | 是 | 探针·未接线（待裁：接线或标一次性） |
| `d3_compare.js` | 可红·未接线 | — | 否 | 第三态探针（缺案卷 ⇒ UNMEASURABLE rc=4） |
| `determinism.sh` | 读数/探针 | — | 否 | 第三态探针（[FLAKY] 明说不得作为证据） |
| `docs_vocab_readout.py` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `emit-failures.sh` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `g1_audit_check.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `gate_inventory_check.js` | 门(有自测) | 有 | 是 | 门（CI/gates 调用） |
| `hardcode_census.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `inject_claim_check.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `l1_manifest.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `l1_manifest_test.js` | 门(有自测) | 有 | 是 | 门（CI/gates 调用） |
| `l2_agui_consume.js` | 门(已接线/无自测) | — | 是 | 探针·未接线（待裁） |
| `l2_casefile.js` | 门(已接线/无自测) | — | 是 | 探针·未接线（待裁，d3_compare 的上游） |
| `l2_render.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `l2_render_test.js` | 门(有自测) | 有 | 是 | 门（CI/gates 调用） |
| `l3_prefs.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `l3_prefs_test.js` | 门(有自测) | 有 | 是 | 门（CI/gates 调用） |
| `p0a_domain_check.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `p0b_replay_check.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `p0c_ratchet_check.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `p0d_writer_map_check.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `paths.env` | data | — | 否 | 数据（环境常量外置），不判断 |
| `r5_switch_test.js` | 门(有自测) | 有 | 是 | 门（CI/gates 调用） |
| `regex_census.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `run_one_cycle.sh` | 可红·未接线 | — | 否 | 一次性真链驱动 |
| `s303_continuation_check.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `stub_llm.py` | 读数/探针 | — | 否 | 联调桩（非生产上游；参数错具名拒绝 rc=2） |
| `surface-count.js` | 门(有自测) | 有 | 是 | 门（CI/gates 调用） |
| `trace_default_check.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `upstream-manifest.sh` | 门(已接线/无自测) | — | 是 | 门（CI/gates 调用） |
| `validate.sh` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
| `version_matrix_check.js` | 门(有自测) | 有 | 是 | 门（CI/gates 调用） |
| `warnings_gate.py` | 门(有自测) | 有 | 是 | 门（CI/gates 调用） |
| `web_removal_probe.js` | 可红·未接线 | — | 否 | 第三态探针（缺入参 ⇒ UNMEASURABLE rc=4） |
| `xray.sh` | 读数/探针 | — | 是 | 门（CI/gates 调用） |

## 人跑工具（**不进 CI 常驻门**，非阻断）

这 9 个能红，但**不进 CI、不进 gates**：它们的价值在"有人按场景跑、并把读数留痕"，
进了常驻门就变成"天天红、没人看"（门一误伤就没人守）。每行都要能回答**谁 / 何时 / 记录什么**。

| 工具 | 谁 | 何时 | 记录什么 |
|---|---|---|---|
| `cellrix_mutants.py` | owner 或代理（周期） | 周期性体检 / 大改判据之后 | 存活清单（真盲区 · 已知不可判分开）进 `docs/observations/<日期>/`；**存活不是红**，只作 advisory |
| `l2_casefile.js` | 代理（人验收轮的开头） | 验收轮先跑 | 生成的 L2 案卷路径与夹具版本（`d3_compare` 依赖它，缺则退 `UNMEASURABLE`） |
| `l2_agui_consume.js` | 代理 | 紧接 `l2_casefile.js` 同一轮 | 夹具版本 + 结论（这一步是消费端，结论要能和案卷对上） |
| `d1_d2_check.js` | owner | 契约变更 / 打 tag 前 | 逐项结果（哪条契约破了）；不进 CI，因为它的输入是人挑的候选集 |
| `agui_conformance.js` | owner | 契约变更 / 打 tag 前 | 日期 + 候选 + 逐步结果；`blocked` 具名，**不算通过** |
| `accept_all.sh` | 代理 | 想确认"重放确定性还在"时 | 三入口结果；口径写在文件头：夹具绿 ≠ 当轮通过，验当轮要传 `ROUND_DIR` |
| `run_one_cycle.sh` | owner | 要一条真链当轮读数时 | `OUT` 目录（`ring.json`/`events`/`svc.log`）；60s 内起不来即具名 FAIL |
| `check_upstream.sh` | 任意 | 怀疑上游指错时 | 当前 `reasoning_endpoint`/`model` 指向（只报事实，不判断对错） |
| `d3_compare.js` | 代理 | 拿到 L2 案卷后 | 对比结论；缺案卷 ⇒ `UNMEASURABLE rc=4`（第三态，不是红也不是绿） |

把这 9 个里任何一个接进 CI 常驻门 ⇒ 判据红（理由：它们要么需要人挑输入，要么产出是"给人看的读数"）。

## 不做清单（JW-Zen 克制：默认不做）

- **不给一次性探针补自测**：探针的产出是读数，读数在文档里可复核；给它加自测是把一次性工具养成常驻仪器。
- **不按"看着没用"删工具**：`可红·未接线` 的那几个已在上面「人跑工具」里写明**谁/何时/记录什么**；删除要连带解释它曾在哪次裁决里出过力。
- **不把"能红"当"该进常驻门"**：能红只说明它分辨得开对错，是否常驻取决于"输入能不能自动准备 + 结论能不能自动判"。
- **不新增常驻仪器**：新需求先看 `tools/` 里有没有现成的读数能力。

## 何时该改这张表

1. `tools/` 增删文件（判据会先红）；2. 某个"未接线"工具被接线或判定为一次性；3. 门获得了 `--selftest`。
