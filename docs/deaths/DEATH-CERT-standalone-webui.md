# 死亡证明 · 独立 WebUI（同构版跑通即脱落）

| 字段 | 内容 |
|---|---|
| id | `standalone-webui` |
| 身份 | **待确认（已执行删除，终局待园丁验收）** —— 删除已落盘，但"正式"不由我签发；园丁按完三个入口后开口才算终局 |
| 执行读数 | PRE `dc31969` · `web/` **1396 文件 / 18M** → POST **目录不存在 / 0 文件**（commit `725c66f`，带 `[large]` 过门） |
| 删后三层 | D1/D2 `rc=0`（`tools/d1_d2_check.js`）· D3 `rc=0`（6 行对照，baseline 冻结 `269f2b7e`）· 反样本仍可红：删 `turn/end` ⇒ 1 · `metadata` 多键 ⇒ 1 · baseline 缺失 ⇒ 4 |
| 同批副作用修复 | `Cargo.toml` workspace 移除 `web`；`ci.yml` / `determinism.sh` 改具名 SKIP；`l1_manifest_test` 核心目录改 `protocol`；`d3_compare --baseline` ⇒ `UNMEASURABLE` rc=4（对照物冻结） |
| 出生 | 合拢期夹具：为了让生态在**没有真正前端**时也能看事件，做的一份独立 WebUI |
| 触发条件 | **登记在坐标**（`helix-mind/docs/helixECO/execution-queue.md` 的「脱落触发条件」段），本证明不复述判据口径，只引用。 |
| 死因 | 它的存在理由是"补上没有前端"，而 AG-UI 出口落地后，这个理由消失 ⇒ **理由消失即死**，不是"没时间维护" |
| 腐殖质（保留，不删） | ① 事件渲染的字段选择经验（哪几个键真被用到）② 布局默认值（栏宽/展开的初始值）③ 证轨只读的交互约束（不可点、不可授权） |
| 受体（谁吸收） | L1/L2/L3 三层（manifest 侧栏 / 选中才开的 additive 出口 / 可删本地偏好）；腐殖质进 L3 默认值 |
| 判据（怎么确认它真死了）**拆三层，不许用"任意合规客户端"这种不可验措辞** | **D1 线层**：AG-UI 事件序列（`RUN_STARTED`/`TEXT_MESSAGE_*`/`RUN_FINISHED`）可从同一 jsonl 派生且字段完整 · **D2 语义层**：钉定版本的参考 SDK 能读 `metadata.verdict`（唯一挂载项）· **D3 渲染层**：自家 renderer 能从上述两者恢复出与 `web/` 时期等价的信息（逐项对照，缺一即红） |
| 不做什么 | **不删历史**（代码留在 git 历史里）；不写墓碑进账本；不伪装成"延期豁免" |
| 落款 | 2026-11-05 · 由死亡证明覆盖，不靠记忆 |

> 为什么现在出这张证明：这条 revisit 从合拢期一直挂到今天，**触发条件早就写下了，只是从没兑现**。
> 「会死的才算活」——如果它永远不死，它就永远是第二个真源。

---

## 同批残留复核（2026-12-05，append-only 追加）

**结论：本轮不清删任何工具。** 起因是"依附 `web/` 的旧工具应当没有对象了"这个假设；逐个真跑后它**被证伪**。

| 工具 | 实测 | 结论 |
|---|---|---|
| `tools/l1_manifest_test.js` | **rc=0**（manifest 新增不触核心哈希） | **活** |
| `tools/l2_render_test.js` | **rc=0**（入口②缺口可见性；缺输入 rc=4） | **活** |
| `tools/l3_prefs_test.js` | **rc=0**（偏好写读回） | **活** |
| `tools/r5_switch_test.js` | **rc=0**（切项目不产生账本事件） | **活** |
| `tools/l2_agui_consume.js` | **rc=1 无参数**（正确：usage 校验），喂 JSONL 即消费 | **活** |
| `tools/web_removal_probe.js` | 需 `<events-dir> <d3-baseline.json>`，无参数时 `UNMEASURABLE` | **活（探针）** |
| `tools/d3_compare.js` | 需 L2 案卷 JSON，无参数时 `UNMEASURABLE` | **活（探针）** |

**判读**：这些工具虽然引用了 `web/`（字符串、注释、旧夹具路径），但它们的**判断对象是 fixtures / JSONL / 哈希**，不依赖那个已删目录。
⇒ **"引用了已删目录" ≠ "没有对象了"**。删掉它们会是本季第 N 次"按标签认，而不按内容认"。

**处置**：五个有 0/1/4 语义的判断型工具已登记进 `tools/gate_inventory_check.js` 的**仅本地门清单**（写明各自守什么）；
两个探针保持未登记（一次性读数，需显式参数；`docs/observations/acceptance-entrypoints.md` 里有跑法）。

**留给下一次的判据**：要删一个工具，先问三句 —— ①它的**判断对象**是文件还是目录？②无参数跑一遍，rc 是 0/1 还是"缺输入"？③有没有 runbook 引用它？
三句都指向"没有对象"才谈死亡证明。
