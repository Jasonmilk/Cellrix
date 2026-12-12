# 腐烂登记**复核**（2026-12-12 · 只重数，不改原行、不改性质）

> 性质：**读数件**。`docs/observations/2026-12-11/decay-recovery.md` 是 append-only 的登记令，
> 本件只把它的**计数与定性**重新量一遍，不覆写它，也不替 owner 改判。
> 依据仓内自述：`README.md:8`「徽章与计数一律不写（会腐）⇒ 要读数就跑命令」。

## 一、逐条重数

| 条目 | 登记里写的 | 今天实测 | 状态 |
|---|---|---|---|
| **5.1** `contract.md` §2.1 事件表 | 5 类（Snapshot/Action/Heartbeat/Suspend/Resume） vs 代码 11 变体 | 表里仍是 **5 行**（`awk 'NR>=36&&NR<=46' … \| grep -c` = 5）；代码侧 `AgentEvent` **11 变体**（词表读数） | **数字未变**；定性需重读，见二 |
| **5.2** `README.zh-CN.md:31` | 仍指 `node web/tests/run_all.js` | 该行**仍在**（`grep -n "node web/tests" README.zh-CN.md` ⇒ :31） | 仍准（断链未修） |
| **5.4** `PLAN-interactive-surface.md` | 仍写「`AgentEvent` **4 变体**」 | 该句**仍在**（S1 节"现状"行） | 仍准（append-only 不互证） |
| **5.6** 旧色板 | "5 处"：README.zh-CN · CONTRIBUTING_AI · SPEC · spec/philosophy · `protocol/src/anaphase.rs:98-99`（2 处） | README.zh-CN **5** · `anaphase.rs` **11** · CONTRIBUTING_AI **0** · SPEC **0** · spec/philosophy **0** | **数字已腐**：三处已清零，而 anaphase.rs 由 2 涨到 11；合计 **16**（不是 5） |

重数命令（不存数、要读就跑）：

```
grep -c "5B5FC7\|18181A\|E4E4E7\|D08770\|71717A" README.zh-CN.md CONTRIBUTING_AI.md SPEC.md spec/philosophy.md protocol/src/anaphase.rs
awk 'NR>=36 && NR<=46' docs/spec/contract.md | grep -cE '^\| `[A-Za-z]'
python3 tools/docs_vocab_readout.py            # 代码侧变体数
```

## 二、5.1 的**定性**要改一句（不是我改判，是记录一个已发生的裁定）

登记把 5.1 标成「**已腐 · 待 owner 裁**」。但 owner 在 2026-12-11 已裁「**子集声明**」：
`contract.md` 只覆盖 `AgentEvent`/`NodeType` 的**核心词**，其余以代码为准（见该文件 §子集声明与 §订正四）。
⇒ 按当轮裁定，§2.1 只列 5 类**不是腐烂，是子集**；「已腐」这个定性写在裁定**之前**。

**同时记一条判据边界（不是漏洞，是口径）**：词表门 `--check` 判的是
`①a == 0`（无已删旧词）+ 声明节三字段，**不判"§2.1 的表是否列全 11 个变体"**。
所以 5.1 这个缺口在门上是**看不见**的——它由子集声明合法覆盖。要变成可判，得先改裁定的口径（②）。

## 三、边界

- 本件**没有改动** `contract.md`、`PLAN`、`README`、`anaphase.rs` 的任何一行（只读）。
- 5.6 的 16 处字面色值与 `ADR-0015` D11 的关系**不在本件裁定范围**（TUI 侧无机器判据，见
  `PLAN-interactive-surface.md` 附录 I.31 的读数与门候选）。
- 是否把 5.6 的条目按新数字重写、5.1 的定性是否改写，**归 owner**；本件只提供重数结果。
