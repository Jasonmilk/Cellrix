# `tools/` 清单（**事实单源**：这个目录里有什么、各自是什么身份）

由 `docs/PLAN-interactive-surface.md` I.61/I.70 的读数量出；**完整性由判据守着**：
`cli/tests/tools_inventory_is_complete.rs` —— 目录里出现清单外的文件 ⇒ 红。

| 文件 | 类别 | 自测 | 已接线 | 处置/说明 |
|---|---|---|---|---|
| `UPSTREAM.sha256` | data | — | 否 | 数据（上游指纹），不判断 |
| `accept_all.sh` | 读数/探针 | — | 否 | 一次性验收驱动（口径已写在文件头：夹具绿≠当轮通过） |
| `adr_anchor.js` | 读数/探针 | — | 是 | 门（CI/gates 调用） |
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

## 不做清单（JW-Zen 克制：默认不做）

- **不给一次性探针补自测**：探针的产出是读数，读数在文档里可复核；给它加自测是把一次性工具养成常驻仪器。
- **不按"看着没用"删工具**：`可红·未接线` 的 5 个要先问"谁该跑它"（属 owner 的 ② 决策），删除要连带解释它曾在哪次裁决里出过力。
- **不新增常驻仪器**：新需求先看 `tools/` 里有没有现成的读数能力。

## 何时该改这张表

1. `tools/` 增删文件（判据会先红）；2. 某个"未接线"工具被接线或判定为一次性；3. 门获得了 `--selftest`。
