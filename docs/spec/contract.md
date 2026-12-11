# Cellrix 契约分卷

> **版本**：v1.0
> **日期**：2026-08-30
> **所属方法论**：phyt-DNA v1.0

---

## 一、CI-144 协议家族对齐

Cellrix 是 **CommonIntents-144 (CI-144)** 协议家族的官方参考实现。

### 1.1 CIN7 (INTENT-7)
- 定义意图模式，将快照结构化为 7 个核心语义字段
- 强制 **256 节点**硬限制
- 每节点 **1MB 内容**限制
- 防止资源受限设备上的 DDoS 和内存耗尽（OOM）

### 1.2 CIC13 (CAPABILITY-13)
- 管理能力授权和确认
- 显示服务器拦截焦点切换
- 路由下游 `sys_suspend` 和 `sys_resume` 命令
- 允许智能体执行本地自我节流

### 1.3 CIB19 (BIND-19)
- 建立传输绑定
- 强制 **19 秒**质数心跳间隔（防止多智能体网络共振）
- **40 秒**客户端超时阈值

---

## 二、AgentEvent 契约

智能体通过 `AgentEvent` 与 Cellrix 通信。

### 2.1 事件类型

| 事件类型 | 说明 | 优先级 |
|---|---|---|
| `Snapshot` | 完整语义快照 | 高（活动客户端完整反序列化） |
| `Action` | 智能体请求的动作 | 中 |
| `Heartbeat` | 19 秒心跳 | 低（CIB19 看门狗） |
| `Suspend` | 智能体请求挂起 | 中（后台自我节流） |
| `Resume` | 智能体请求恢复 | 中 |

### 2.2 Snapshot 结构

```json
{
  "view_hash": "sha256:...",
  "nodes": [
    {
      "id": "text_1",
      "node_type": "text_panel",
      "slot": "main",
      "content": "...",
      "coords": {"row": 0, "col": 0, "height": 10, "width": 80},
      "interactive": true,
      "metadata": {}
    }
  ],
  "focus": "text_1",
  "manifest": {...}
}
```

---

## 三、语义节点契约

每个语义节点遵循 CIN7 规范。

### 3.1 节点字段

| 字段 | 类型 | 说明 | 必填 |
|---|---|---|---|
| `id` | string | 唯一节点 ID | ✅ |
| `node_type` | string | 节点类型（text_panel/button/input/list/...） | ✅ |
| `slot` | string | 槽位标识（main/sidebar/status/...） | ✅ |
| `content` | string | 节点内容（≤1MB） | ✅ |
| `coords` | object | 物理坐标（row/col/height/width） | ✅ |
| `interactive` | bool | 是否可交互 | ✅ |
| `metadata` | object | 扩展元数据 | ❌ |

### 3.2 节点类型

| 类型 | 说明 | 交互方式 |
|---|---|---|
| `text_panel` | 文本面板 | 只读 |
| `button` | 按钮 | 点击 |
| `input` | 输入框 | 文本输入 |
| `list` | 列表 | 选择 |
| `table` | 表格 | 行列选择 |
| `chart` | 图表 | 数据点查看 |

---

## 四、传输契约

### 4.1 UDS（Unix 域套接字）
- 默认传输方式
- 路径：`/tmp/cellrix.sock`（可配置）
- 支持多路复用

### 4.2 Stdio
- 标准输入输出传输
- 适用于嵌入式场景
- 支持单客户端

### 4.3 TCP
- 网络传输
- 端口：8443（可配置）
- 支持多客户端

---

## 五、能力契约

### 5.1 焦点管理
- 显示服务器拦截焦点切换
- 后台客户端无法窃取焦点
- 活动客户端独占输入

### 5.2 自我节流
- `sys_suspend`：智能体请求挂起（后台模式）
- `sys_resume`：智能体请求恢复（活动模式）
- 挂起期间不接收输入事件

---

*《Cellrix 契约分卷》v1.0 完。*

---

## 子集声明（2026-12-11 · append-only 追加，不改上文）

本文档**只覆盖**：`AgentEvent` 与 `NodeType` 的**核心词**（见上表），以及传输层的基本形状。
**其余一律以代码为准**：`protocol/src/{agent_event,snapshot}.rs` 是**唯一权威源**，本文档是其**投影**。

- 判定归属：**代码是事实，文档是投影**；新增/删除词由 owner 裁，文档随后跟上。
- 已移除的历史词：`status_bar` · `tab_bar`（代码已无此类型，留着会腐）。
- 机器读数：`python3 tools/docs_vocab_readout.py`（只报数，不判红）。

### 订正（2026-12-11 · append-only）

上节写「机器读数：`docs_vocab_readout.py`（只报数，不判红）」——**当天即被写旧**：
该脚本已加 `--check`（**红门**：`①a == 0` 且本声明存在），并被 `cli/tests/docs_vocab_gate.rs` 调用。
现况：
- **无参数** ⇒ 只报数，rc 恒 0（含面计数分项）；
- **`--check`** ⇒ 红门，rc=0/1，**不跑面计数**（避免把面计数的 rc 混进门）。

### 订正二（2026-12-11 · append-only）

上节的"子集声明"判定，**机器实际做的是双字符串断言**：
① 文档里出现字面量「子集声明」；② `①a == 0`。**它不解析字段**，因此"声明"可以被写成一句空话而仍判绿。
⇒ 现况命名：**双字符串断言**（不叫"结构化"）。
⇒ 升级路径（未做）：声明节内提供机器可读字段（如 `covers = ["AgentEvent","NodeType"]` / `authority = "protocol/src/*.rs"`），
判据改为**解析这些字段**并断言其值；届时本条一并订正。

### 子集声明 · 机器可读字段（2026-12-11 · append-only）

- covers = ["AgentEvent", "NodeType"]
- authority = "protocol/src/agent_event.rs,protocol/src/snapshot.rs"
- scope = "core words only; transport shape described elsewhere"

### 订正三（2026-12-11 · append-only）

上节"双字符串断言"**已升级为结构化断言**：`--check` 现在**解析**声明节的三个字段
（`covers` / `authority` / `scope`），并断言 `authority` 里的**每条路径都存在**。
- 缺字段 ⇒ 红（实测：删掉 `scope` ⇒ `缺字段=['scope'] ⇒ RED`，rc=1）
- 权威源路径不存在 ⇒ 红（实测：改成 `protocol/src/no_such_file.rs` ⇒ RED）
故"声明可写成空话仍绿"这条**已不成立**；仍不解析的只剩 `covers` 的**取值是否合理**（非空即可）。

### 订正四（2026-12-11 · append-only）

订正三还有**半格没说**：三字段当时是**全文**搜索 ⇒ 字段被搬出声明节（搬进订正段、甚至搬进代码块）仍然绿。
「声明在、字段在、但不在该在的地方」，人读时却会以为节内自足。现况：

- 三字段**只在本节（标题含「子集声明」+「机器可读字段」）内认**；节不在 ⇒ 红（不退回全文搜索）。
- `covers` 必须**非空**（订正三写的「非空即可」过去只是措辞，机器连空清单也放行；现在真判）。
- 输出多两列：`声明节=在/缺`、`covers空=True/False`。

实测（`cli/tests/docs_vocab_extractor_self_test.rs`，临时树，四个方向）：
字段搬出节 ⇒ rc=1 · 空 `covers` ⇒ rc=1 · 无该节 ⇒ rc=1 · 三字段在节内 ⇒ rc=0。
仍**不判**：`covers` 的**取值是否合理**（只判非空）、`scope` 文案是否描述了真覆盖面。
