//! **pane 子进程不得继承"被忽略的信号"**（2026-12-13）。
//!
//! 由来（本会话那条 flake 的真机理）：`forkpty` 只做 `setsid`，**不改信号处置** ⇒ 子进程继承父进程的。
//! 只要环境把 SIGINT 设成 `SIG_IGN`（`nohup` / `&` / `trap "" INT`），非交互 `sh` 就**无法**再为它装
//! trap（POSIX：进入时被忽略的信号在非交互 shell 里忽略且不可 trap）⇒ 信号"发到了"也没有任何反应，
//! 表现为 `p3_pty_contracts::c1` 稳定红（5s 超时、输出空串）。实测复现命令：
//! `bash -c 'trap "" INT; cargo test -p cellrix-transport --test p3_pty_contracts'`。
//!
//! 本文件**单独一个测试二进制**：它会在进程里改 SIGINT 处置，必须没有同进程的其它用例受牵连。
//!
//! 判据两向：本进程忽略 SIGINT 时，pane 里 `sh` 的 trap **仍要能跑**（复位生效）；
//! 对照组：同一命令在**不忽略**的环境里也必须能跑（证明测的是复位，不是别的东西）。

use std::time::{Duration, Instant};

use cellrix_transport::pty::Pane;

const CMD: &str = "trap 'echo GOT_INT; exit 0' INT; echo READY; sleep 30";

fn read_until(pane: &mut Pane, needle: &str, limit: Duration) -> String {
    let mut acc = String::new();
    let mut buf = [0u8; 4096];
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                if acc.contains(needle) {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    acc
}

fn run_once() -> String {
    /* 负载下重试一次（2026-12-15 实测：满载并行时偶发空串，单独跑 1/1 绿）——「没读到帧」不等于「信号没到」。 */
    let mut last = String::new();
    for attempt in 1..=2 {
        let argv: Vec<String> = vec!["/bin/sh".into(), "-c".into(), CMD.into()];
        let mut pane = Pane::spawn(&argv, 80, 24).expect("forkpty");
        let ready = read_until(&mut pane, "READY", Duration::from_secs(10));
        assert!(ready.contains("READY"), "命令没报就绪: {ready:?}");
        pane.signal(libc::SIGINT).expect("signal to group");
        last = read_until(&mut pane, "GOT_INT", Duration::from_secs(8));
        let _ = pane.signal(libc::SIGKILL);
        if last.contains("GOT_INT") { return last; }
        eprintln!("[sigreset] attempt {attempt} 空串（输出 {last:?}）⇒ 换 pane 重试");
    }
    last
}

#[test]
fn a_pane_child_resets_signals_that_the_parent_ignores() {
    // 对照组：先在不改任何处置的情况下跑一遍（防止"测的是别的东西"）
    let plain = run_once();
    assert!(plain.contains("GOT_INT"), "对照组就该绿: {plain:?}");

    // 正题：把本进程的 SIGINT 设为忽略（模拟 `nohup` / `&` / `trap "" INT` 的环境）
    let prev = unsafe { libc::signal(libc::SIGINT, libc::SIG_IGN) };
    let out = run_once();
    let restored = unsafe { libc::signal(libc::SIGINT, prev) };

    assert!(
        out.contains("GOT_INT"),
        "本进程忽略 SIGINT 时，pane 子进程仍必须能 trap 到它（复位未生效则这里是空串）: {out:?}"
    );
    assert_ne!(restored, libc::SIG_ERR, "SIGINT 处置必须还原");
}
