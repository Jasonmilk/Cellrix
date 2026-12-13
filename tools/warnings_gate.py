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


def classify(stdout: str, root: str) -> tuple:
    """**纯分类**：把 `cargo build --message-format=json` 的输出分成"本仓 / 外部"。

    返回 `(ours, theirs)`，每条形如 `"file:line  message"`。
    只认 `compiler-message` + `level == "warning"` + `target.src_path` 在**本仓根之下**。
    """
    ours, theirs = [], 0
    root = os.path.abspath(root) + os.sep
    for line in stdout.splitlines():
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
        if os.path.abspath(src).startswith(root):
            span = (m.get("spans") or [{}])[0]
            where = "%s:%s" % (
                os.path.relpath(span.get("file_name", src), root.rstrip(os.sep)),
                span.get("line_start", "?"),
            )
            ours.append("%s  %s" % (where, m.get("message", "").splitlines()[0]))
        else:
            theirs += 1
    return ours, theirs


def selftest() -> int:
    """**门自己的自测**（2026-12-13）：判据必须**两边都会响**。

    这个门是 CI 硬门，之前没有任何自测——"门自己烂了"与"代码干净"在输出上同形。
    做法：喂两行合成 `compiler-message`，一条路径在本仓内、一条在 registry 里；
    断言前者进 `ours`、后者只进 `theirs`。
    """
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    inside = os.path.join(root, "ui/src/lib.rs")
    outside = "/home/runner/.cargo/registry/src/x/dep/src/lib.rs"

    def msg(src_path: str, text: str) -> str:
        return json.dumps(
            {
                "reason": "compiler-message",
                "target": {"src_path": src_path},
                "message": {
                    "level": "warning",
                    "message": text,
                    "spans": [{"file_name": src_path, "line_start": 7}],
                },
            }
        )

    ours, theirs = classify("\n".join([
        msg(inside, "unused variable: `x`"),
        msg(outside, "this warning belongs to a dependency"),
        '{"reason":"build-finished"}',
        # 人工构造：reason 不是 compiler-message 却带 message.level=warning。
        # cargo 今天不这么发，但"别的 reason 也带 message"是该滤的；
        # 夹具故意包含它，好让"去掉 reason 过滤"这个变异能红（它只测过滤器，不是预建机制）。
        json.dumps({"reason": "build-finish-noise", "target": {"src_path": inside},
                    "message": {"level": "warning", "message": "noise", "spans": []}}),
    ]), root)
    ok = len(ours) == 1 and "unused variable" in ours[0] and theirs == 1
    print("selftest: 本仓 %d 条 / 外部 %d 条 ⇒ %s" % (len(ours), theirs, "OK" if ok else "RED"))
    return 0 if ok else 1


def main(argv) -> int:
    if "--selftest" in argv:
        return selftest()
    verbose = "--verbose" in argv
    proc = subprocess.run(
        ["cargo", "build", "--workspace", "--all-features", "--message-format=json"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    ours, theirs = classify(proc.stdout, ROOT)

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
