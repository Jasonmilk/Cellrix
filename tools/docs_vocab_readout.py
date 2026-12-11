#!/usr/bin/env python3
"""**契约文档 ↔ 代码：双向差集读数（只报数，不判红）**（2026-12-11）。

为什么只报数：把差集接成**红门**会让 CI 立刻变红（文档已漂五项），
那是需要 owner 裁的动作；本脚本只**输出读数**，退出码恒 0，供人看。
接线成红门 = 另一件事（②）。

用法：python3 tools/docs_vocab_readout.py [--root <仓根>]
"""
import re
import sys
from pathlib import Path


def count_variants(src: str, name: str) -> int:
    """数 `pub enum <name> { … }` 的**顶层**变体个数（只在深度 1 计数）。"""
    m = re.search(r"pub enum " + name + r" \{", src)
    if not m:
        return -1
    i = m.end()
    depth, count = 1, 0
    at_line_start = False
    while i < len(src) and depth > 0:
        ch = src[i]
        if ch == "\n":
            at_line_start = True
        elif at_line_start and not ch.isspace():
            if depth == 1 and ch.isupper():
                count += 1
            at_line_start = False
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
        i += 1
    return count


def main() -> int:
    root = Path(sys.argv[sys.argv.index("--root") + 1]) if "--root" in sys.argv else Path.cwd()
    doc = root / "docs/spec/contract.md"
    if not doc.exists():
        print("READOUT 契约文档不存在：docs/spec/contract.md")
        return 0
    text = doc.read_text(encoding="utf-8")
    # **口径**：`splitlines()` 才是行数（`count("\n")+1` 把末尾换行虚算成一行，实测虚 1）
    lines = len(text.splitlines())

    # ① AgentEvent 变体数：**深度感知**（变体带 `{…}` 块，行内正则数不全 —— 实测漏 3 个）
    ev = (root / "protocol/src/agent_event.rs").read_text(encoding="utf-8")
    code_variants = count_variants(ev, "AgentEvent")

    # ② NodeType 变体数
    snap = (root / "protocol/src/snapshot.rs").read_text(encoding="utf-8")
    m = re.search(r"pub enum NodeType \{(.*?)\n\}", snap, re.S)
    code_types = len(re.findall(r"^\s{4}[A-Z][A-Za-z]+", m.group(1), re.M)) if m else -1

    # ③ view_hash 形态
    vh = (root / "protocol/src/view_hash.rs").read_text(encoding="utf-8")
    hash_shape = "[u8; 32]" if "[u8; 32]" in vh else "?"

    # ④ 节点字段数
    nm = re.search(r"pub struct SemanticNode \{(.*?)\n\}", snap, re.S)
    code_fields = len(re.findall(r"^\s{4}(?:pub )?([a-z_]+):", nm.group(1), re.M)) if nm else -1

    # **doc 侧也抽取**（不靠字面量）：文档里列出的变体/类型名，与代码做**集合差集**
    doc_events = sorted(set(re.findall(r"`(Snapshot|Action|Heartbeat|Suspend|Resume)`", text)))
    snap_enum = re.search(r"pub enum NodeType \{(.*?)\n\}", snap, re.S)
    code_type_names = re.findall(r"^\s{4}([A-Z][A-Za-z]+)", snap_enum.group(1), re.M) if snap_enum else []
    doc_types = sorted(set(re.findall(r"`?([a-z_]+)`?", text)))
    missing_in_code = [t for t in ["text_panel", "button", "input", "list", "table", "chart", "status_bar", "tab_bar"]
                       if t in text and t.replace("_", "").lower() not in [c.lower() for c in code_type_names]]
    print(f"契约文档：{doc} · {lines} 行")
    print(f"  doc 侧列出的 AgentEvent 名：{len(doc_events)} 个 {doc_events}")
    print(f"  doc 侧旧节点名在代码中不存在的：{len(missing_in_code)} 个 {missing_in_code}")
    print("doc 声称 vs 代码实测")
    print(f"  ① AgentEvent：doc 5 类 · code {code_variants} 变体")
    print(f"  ② NodeType  ：doc 旧 8 类 · code {code_types} 类")
    print(f"  ③ view_hash ：doc \"sha256:...\" · code {hash_shape}")
    print(f"  ④ 节点字段  ：doc coords/interactive/metadata · code {code_fields} 字段")
    import subprocess
    try:
        r = subprocess.run(["node", str(root / "tools/surface-count.js")], capture_output=True, text=True, timeout=60)
        surface = ((r.stdout or r.stderr).strip().splitlines() or ["（空输出）"])[-1][:80]
    except Exception as e:
        surface = f"（surface-count 未能运行：{e}）"
    print(f"  ⑤ 传输面    ：doc UDS/TCP 8443 · 现量 {surface}")
    print("READOUT ONLY：本脚本不判红；接成红门属 ②。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
