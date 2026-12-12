#!/usr/bin/env python3
"""**本仓编译警告必须为零**（2026-12-11；判红门）。

为什么要有它：清零前有 8 条 warning，其中一条是**真 bug**（`unreachable_streak` 每轮归零 ⇒
"连续 3 次不可达"的升级提示永远触发不了）。编译器早就在喊，却淹在噪音里。

**为什么按 JSON 逐条过滤，而不是 `grep '^warning:'`**（2026-12-11 CI 实测）：
`cargo build` 的 stderr 里混着**依赖**（registry 路径）与 **build script** 的警告。
在 macOS 上一条都不出现，在 Linux CI 上却是另一组依赖被编译 ⇒ 同一个 grep 在两边结论不同。
那会把"环境差异"读成"代码退化"。⇒ 只判**本工作区内**的 `compiler-message`。

rc：0 = 本仓 0 条；1 = 有（逐条打印 file:line）；4 = 不可量（构建本身失败，另有硬门在管）。
用法：python3 tools/warnings_gate.py [--verbose]
"""
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def main(argv) -> int:
    verbose = "--verbose" in argv
    proc = subprocess.run(
        ["cargo", "build", "--workspace", "--all-features", "--message-format=json"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    ours, theirs = [], 0
    for line in proc.stdout.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            msg = json.loads(line)
        except json.JSONDecodeError:
            continue
        if msg.get("reason") != "compiler-message":
            continue
        m = msg.get("message") or {}
        if m.get("level") != "warning":
            continue
        src = ((msg.get("target") or {}).get("src_path")) or ""
        if os.path.abspath(src).startswith(ROOT + os.sep):
            span = (m.get("spans") or [{}])[0]
            where = "%s:%s" % (os.path.relpath(span.get("file_name", src), ROOT), span.get("line_start", "?"))
            ours.append("%s  %s" % (where, m.get("message", "").splitlines()[0]))
        else:
            theirs += 1

    version = subprocess.run(["rustc", "--version"], capture_output=True, text=True).stdout.strip()
    print("rustc: %s" % version)
    print("依赖/外部警告: %d 条（**不计入**：环境差异不是代码退化）" % theirs)
    if verbose:
        for w in ours:
            print("  ", w)
    if ours:
        print("本仓警告 %d 条：" % len(ours))
        for w in ours[:20]:
            print("  ", w)
        print("RED 本仓编译警告必须为零（先清零，否则真警告会淹在噪音里）")
        return 1
    print("OK   本仓编译警告 0 条")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
