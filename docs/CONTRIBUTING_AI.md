# Cellrix AI & Developer Design Guidelines v1.0

This document serves as the ground-truth design specification and AI prompting instruction for Cellrix. All code generation, refactoring, and AI-assisted PR reviews MUST strictly align with the principles detailed below.

---

## 1. Core Architectural Pillars

### Pillar A: Immutable Decoupling (The Crate Boundaries)
- **`cellrix-protocol`**: ZERO dependency. Pure mathematics, JSON and MessagePack serializations. It MUST be able to compile to WebAssembly (WASM) out of the box to support future WebUI revolutions.
- **`cellrix-layout`**: Pure mathematical spatial solver. It only knows `LayoutRect` and coordinate geometry. It MUST NOT import any terminal UI crates (like `ratatui` or `crossterm`).
- **`cellrix-ui`**: The dumb projection and rendering layer. It consumes `cellrix-layout` outputs and translates them into terminal buffer cells.

### Pillar B: Somatic Monasticism (The Aesthetic Philosophy)
- **Volcano Base Color**: `#18181A` (RGB: 24, 24, 26).
- **Somatic Indigo Highlight**: `#5B5FC7` (RGB: 91, 95, 199).
- **Slate Gray secondary**: `#71717A` (RGB: 113, 113, 122).
- **Amber Warning**: `#D08770` (RGB: 208, 135, 112).
- Colors MUST only represent system and interaction states, NEVER decorative elements.
- Layout scaling is equivalent to spacing density (Balanced, Compact, Spacious) rather than pixel font size.

---

## 2. Interaction & Keyboard Manifesto

All keybindings must respect professional developer habits (Vim, Tmux, Claude Code, and Nano).

1. **Focus Cycling**:
   - `Tab`: Cycle focus forward through ALL visible, interactive nodes (Sidebar -> Main -> Bottom -> Sidebar).
   - `Shift+Tab`: Cycle focus backward.
2. **Tab switching**:
   - `Alt+Left` / `Alt+Right` (equivalent to Mac `Option+Left/Right`): Cycle between tabbed active nodes inside a single slot.
3. **Zen Mode**:
   - `Ctrl+O` (aligned with Nano): Expand the focused node's slot weight to 100% and collapse others to 0%. Press `Ctrl+O` again to restore. Single-character keys (like `z`) are discouraged in editing contexts to prevent input collision.
4. **Clean Mouse Copy-Paste**:
   - Normal drag-select is reserved for the terminal emulator's native OS copy-paste (Shift + Drag is universally supported as native bypass).
   - `Alt/Opt + Drag`: Triggers Cellrix's high-precision spatial `MouseSelector`, performing clean, zero-pollution semantic text extraction (bypassing window borders and cross-column mixture) and writing it to the system clipboard via `arboard`.
5. **Redraw Command**:
   - `Ctrl+L`: Redraw the whole screen to clear ghost shadows.

---

## 3. Strict Safety & Robustness Guarantees (The Google standard)

- **Zero Panic Parser**:
  - The `parse_snapshot_gracefully` function MUST NOT panic under any malformed, corrupted, or malicious payload.
  - A maximum limit of 256 nodes per snapshot and 1MB content size per node must be strictly enforced.
- **Hermetic Hermit Tests**:
  - All integration tests under `tests/` and crate-level `tests/*_test.rs` must be hermetic. No network I/O, no reliance on global system states.


---

## 4. 正则使用纪律（owner 2026-12-05；append-only 追加）

> 起因：一轮工具改动里，**我自己写错了两处正则** —— ① `/ADR-\d{4}/` 把 `ADR-20261025-…` 截成 `2026`，
> 凭空报"悬空引用"；② 去掉左边界后 `XADR-0048` 被当成真引用。**正则的错误是静默的**：它不报错，只给错答案。

**规则（S1–S4，从属"事实单源"与"确定性优先"）**

| 条 | 规则 | 验收 |
|---|---|---|
| **S1 引擎** | 处理**不可信输入**的 MUST 用线性时间引擎（Rust `regex` / Go `regexp` / RE2）；禁 PCRE / C++ `std::regex` / V8 `RegExp` 解析用户输入 | 选型写在 README 或 ADR 里 |
| **S2 模式** | MUST NOT 写嵌套量词 `(X+)+` / 互斥重叠分支；SHOULD 复用既有校验模式库 | 每条正则带**来源注释或测试** |
| **S3 测试** | 每条正则 MUST 有测试：**应匹配 ≥3 · 应拒绝 ≥3 · 10^4 量级长输入性能基线（<100ms）· 失败分支的反向断言** | 测试入 CI，超时即 fail |
| **S4 边界** | **解析结构化数据（JSON/URL/邮箱/HTML）禁正则**，用专用库或 parser；字面量 grep / split 优先 | 代码评审 |

**本仓的落地形状**（已做，不是承诺）：
- `tools/adr_anchor.js` 的 ADR 号正则带 **4 类 check**（匹配 3 / 拒绝 4 / 长输入 / 反向断言），并把**样本用拼接生成**——
  否则工具扫到自己的源码，会把测试用的假号当成"悬空引用"（实测踩过）。
- `tools/version_matrix_check.js` 读 `PROTOCOL_VERSION` **不用正则**（定长前缀 + `indexOf`），因为那是结构化读取。

**一句话**：**能用字符串操作就不用正则；非用不可，就带测试与左/右边界，并记住"它不报错，只给错答案"。**
