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


def count_variants(src: str, name: str) -> list:
    """`pub enum <name> { … }` 的**顶层**变体名（只在深度 1 收集）。"""
    m = re.search(r"pub enum " + name + r" \{", src)
    if not m:
        return []
    i, depth, out = m.end(), 1, []
    at_line_start = False
    while i < len(src) and depth > 0:
        ch = src[i]
        if ch == "\n":
            at_line_start = True
        elif at_line_start and not ch.isspace():
            if depth == 1 and ch.isupper():
                j = i
                while j < len(src) and (src[j].isalnum() or src[j] == "_"):
                    j += 1
                out.append(src[i:j])
            at_line_start = False
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
        i += 1
    return out


def snake(name: str) -> str:
    """Rust 变体名 → serde `snake_case` 线名（`TextPanel` → `text_panel`）。

    **为什么要有这一步**：文档写 `text_panel`、代码写 `TextPanel`，两者**是同一个词**；
    不做归一化会把"命名风格差异"误读成"七个词不存在"。
    """
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def main() -> int:
    # **默认根 = 脚本所在仓**（2026-12-11 实测：从父目录跑会去找 `../protocol/src` 并崩）
    root = (
        Path(sys.argv[sys.argv.index("--root") + 1])
        if "--root" in sys.argv
        else Path(__file__).resolve().parent.parent
    )
    doc = root / "docs/spec/contract.md"
    snap = (root / "protocol/src/snapshot.rs").read_text(encoding="utf-8")
    ev = (root / "protocol/src/agent_event.rs").read_text(encoding="utf-8")
    code_events = count_variants(ev, "AgentEvent")
    code_types = count_variants(snap, "NodeType")
    if not doc.exists():
        print("READOUT 契约文档不存在：docs/spec/contract.md")
        return 0
    text = doc.read_text(encoding="utf-8")

    # **doc 侧抽取**：**只取表格行**（`| … |`）。全文反引号会把 `agent_event`/`sys_resume`
    # 这类**非词表词**混进来，接成红门即永久红。
    table_rows = [ln for ln in text.splitlines() if ln.strip().startswith("|")]
    doc_words = set()
    for ln in table_rows:
        doc_words |= set(re.findall(r"`([a-z_]{3,})`", ln)) | set(re.findall(r"`([A-Z][A-Za-z]+)`", ln))
    doc_words_norm = {snake(w) for w in doc_words}
    code_norm = {snake(c) for c in code_types} | {snake(c) for c in code_events}

    # **双向差集**
    doc_only = sorted(w for w in doc_words_norm if w not in code_norm and "_" in w)
    code_only = sorted(w for w in code_norm if w not in doc_words_norm)

    print(f"契约文档：{doc} · {len(text.splitlines())} 行（splitlines 口径）")
    print(f"  代码侧：AgentEvent {len(code_events)} 变体 · NodeType {len(code_types)} 类")
    # **分列**（2026-12-11）：表格**列名**不是词表词，与真漂分开报，否则接门即永久红。
    column_names = {"node_type", "slot_binding", "node_id", "content", "label", "focused"}
    real_drift = [w for w in doc_only if w not in column_names]
    meta_only = [w for w in doc_only if w in column_names]
    print(f"  ①a doc→code 真漂（旧词已不存在）：{len(real_drift)} 个 {real_drift}")
    print(f"  ①b 非词表词（表格列名/字段名，不参与判据）：{len(meta_only)} 个 {meta_only}")
    print(f"  ② code→doc 缺（代码有、文档无）：{len(code_only)} 个")
    for i in range(0, len(code_only), 8):
        print(f"      {code_only[i:i+8]}")

    # **`--check`：红门**（owner 2026-12-11 裁定「子集声明」后接线）。
    # 判据：①a == 0（零状态，无可继续残留的旧词）**且**文档含子集声明。
    if "--check" in sys.argv:
        # **结构化断言**（2026-12-11 升级）：解析声明节里的机器可读字段。
        # 三字段缺一即红；`authority` 里的路径**必须存在**（这是可证伪的部分）。
        decl = "子集声明" in text
        covers = re.search(r"^- covers = \[([^\]]*)\]", text, re.M)
        auth = re.search(r'^- authority = "([^"]+)"', text, re.M)
        scope = re.search(r'^- scope = "([^"]+)"', text, re.M)
        missing = [n for n, v in (("covers", covers), ("authority", auth), ("scope", scope)) if v is None]
        auth_ok, bad_paths = True, []
        if auth:
            for pth in [p.strip() for p in auth.group(1).split(",") if p.strip()]:
                if not (root / pth).exists():
                    auth_ok = False
                    bad_paths.append(pth)
        ok = (len(real_drift) == 0) and decl and not missing and auth_ok
        print(
            f"CHECK ①a={len(real_drift)} 声明={decl} 缺字段={missing} "
            f"权威源路径缺失={bad_paths} ⇒ {'PASS' if ok else 'RED'}"
        )
        return 0 if ok else 1

    # ⑤ **取现量 + 分列读数**（不吞汇总行）
    import subprocess
    try:
        r = subprocess.run(["node", str(root / "tools/surface-count.js")], capture_output=True, text=True, timeout=60)
        lines = (r.stdout or r.stderr).strip().splitlines()
        print("  ⑤ 面计数（分项 / 汇总 / 量具 rc）：")
        for ln in lines[:6]:
            print(f"      {ln[:96]}")
        print(f"      量具 rc={r.returncode}（4 = 有项不可量，属具名跳过）")
    except Exception as e:
        print(f"  ⑤ 面计数未能运行：{e}（不静默）")

    print("READOUT ONLY：本脚本不判红（rc 恒 0）；加 `--check` 才是红门。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
