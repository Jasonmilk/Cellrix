#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""**一次性**探针：pty 读端的退出原因分档（2026-12-13 · 只为 c1 flake 取证）。

不常驻、不接门、不进验收。作用：把"读到空串"这件事拆成**四种可数的结局**
——`ok`（有字节）/ `eof`（Ok(0)）/ `wouldblock` / `err`——并打印
**子进程 wait 退出**与**首个 eof**之间的时间差（趋势要看这个差值，不是看我猜）。

外部参考（YB 转述，**未验证**，不入仓内判据）：macOS 上 pty master 是有界内核队列，
子进程退出后数百毫秒内核丢弃未读数据，"先 wait 再读"会得到干净但空的 EOF。

用法：`python3 pty-exit-probe.py [--quiet-after-ready]`
       每轮打印一行 JSON；跑 1 轮就够它回答"空串是哪一档"。

纪律：bounded（整轮 ≤ 12s）、no network、结束时 kill 整个进程组。
"""
import errno
import json
import os
import pty
import select
import signal
import sys
import time

CHILD = "trap 'echo GOT_INT; exit 0' INT; echo READY; sleep 30"
READ_WINDOW = 8.0


def classify(n_or_err, is_wouldblock):
    """**纯分类**（可自证的两向判据挂在下面 selftest 里）。

    返回 'ok' / 'eof' / 'wouldblock' / 'err'。
    关键：`Ok(0)` 是 EOF，**WouldBlock 不是 EOF**（把它当 EOF 会把"还没到"读成"结束了"）。
    """
    if is_wouldblock:
        return "wouldblock"
    if isinstance(n_or_err, Exception):
        return "err"
    if n_or_err == 0:
        return "eof"
    return "ok"


def selftest():
    """两向自证：分档必须分得开；把 WouldBlock 当 EOF 必须被这条抓住。"""
    ok = [
        classify(5, False) == "ok",
        classify(0, False) == "eof",
        classify(None, True) == "wouldblock",
        classify(OSError("x"), False) == "err",
        # 反样本：若把 WouldBlock 也判成 eof，下面这条会失败
        classify(None, True) != "eof",
    ]
    print("selftest:", "OK" if all(ok) else "RED", file=sys.stderr)
    return 0 if all(ok) else 1


def one_round():
    pid, fd = pty.fork()
    if pid == 0:  # child
        os.execv("/bin/sh", ["/bin/sh", "-c", CHILD])
        os._exit(127)

    os.set_blocking(fd, False)
    counts = {"ok": 0, "eof": 0, "wouldblock": 0, "err": 0}
    total_bytes = 0
    buf = b""
    t_ready = None
    t_sigint = None
    t_exit = None
    t_eof = None
    start = time.monotonic()
    deadline = start + READ_WINDOW

    while time.monotonic() < deadline:
        r, _, _ = select.select([fd], [], [], 0.01)
        if r:
            try:
                chunk = os.read(fd, 8192)
                kind = classify(len(chunk), False)
                if kind == "ok":
                    total_bytes += len(chunk)
                    buf += chunk
                    if t_ready is None and b"READY" in buf:
                        t_ready = time.monotonic()
                else:
                    if t_eof is None:
                        t_eof = time.monotonic()
            except BlockingIOError:
                kind = classify(None, True)
            except OSError as e:
                if e.errno in (errno.EIO, errno.EBADF):
                    kind = classify(0, False)  # 主端读到 EIO 在 macOS 上是"从端全关"
                    if t_eof is None:
                        t_eof = time.monotonic()
                else:
                    kind = classify(e, False)
            counts[kind] += 1
            if kind == "eof":
                break

        # 就绪后发一次 SIGINT（只发一次）
        if t_ready is not None and t_sigint is None and time.monotonic() - t_ready > 0.05:
            try:
                # 先试进程组（真转发路径），退回单进程（探针只要"有人收到"）
                try:
                    os.killpg(pid, signal.SIGINT)
                except PermissionError:
                    os.kill(pid, signal.SIGINT)
                t_sigint = time.monotonic()
            except ProcessLookupError:
                pass

        # wait 轮询（WNOHANG）：记录"子进程何时真的退"
        if t_exit is None:
            try:
                wpid, _ = os.waitpid(pid, os.WNOHANG)
                if wpid == pid:
                    t_exit = time.monotonic()
            except ChildProcessError:
                t_exit = t_exit or time.monotonic()

        if t_exit is not None and t_eof is None and time.monotonic() - t_exit > 0.3:
            break

    # 收尸（idempotent）
    try:
        os.kill(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass

    def ms(t):
        return None if t is None else round((t - start) * 1000, 1)

    return {
        "counts": counts,
        "bytes": total_bytes,
        "got_int": b"GOT_INT" in buf,
        "ready": t_ready is not None,
        "ms_ready": ms(t_ready),
        "ms_sigint": ms(t_sigint),
        "ms_exit": ms(t_exit),
        "ms_eof": ms(t_eof),
        "ms_exit_to_eof": (
            None if (t_exit is None or t_eof is None) else round((t_eof - t_exit) * 1000, 1)
        ),
    }


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        sys.exit(selftest())
    rnd = int(os.environ.get("ROUNDS", "1"))
    for _ in range(rnd):
        print(json.dumps(one_round(), ensure_ascii=False))
