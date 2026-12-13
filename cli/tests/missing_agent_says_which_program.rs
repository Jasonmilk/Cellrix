//! **起不来的子进程要说出"是哪个程序"**（2026-12-12）。
//!
//! 原来只透出 `I/O error: No such file or directory (os error 2)`——用户刚敲的命令名在信息里
//! **一个字都没有**，等于让他自己猜哪处写错。判据两向：
//!   · 指向不存在的程序 ⇒ 失败信息里**含该程序路径**，并给出可行动的提示（`--exec`）；
//!   · 指向可用的程序 ⇒ 正常出快照（不得被这层包装弄坏）。
//!
//! 这条属"纯净单元"：起子进程一次、无端口、无 pty、无进程级 env。

use std::process::Command;

#[test]
fn a_missing_executable_names_itself_in_the_error() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let out = Command::new(bin)
        .args(["snapshot", "--mode", "stdio", "--exec", "/nonexistent/doubao-agent"])
        .output()
        .expect("run cli");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.status.success(), "不存在的程序必须失败：{text}");
    assert!(
        text.contains("/nonexistent/doubao-agent"),
        "错误信息必须含**那个程序路径**（否则用户只能猜）：{text}"
    );
    assert!(
        text.contains("--exec"),
        "错误信息要指向那个参数（可行动）：{text}"
    );
}

#[test]
fn a_working_executable_still_produces_a_snapshot() {
    let bin = env!("CARGO_BIN_EXE_cellrix-cli");
    let agent = std::path::Path::new(bin).with_file_name("mock-agent");
    if !agent.exists() {
        eprintln!("NEEDS-INPUT: mock-agent 不在（单目标跑不会构建它）⇒ 本用例**未验**，不假装通过");
        return;
    }
    let out = Command::new(bin)
        .args([
            "snapshot", "--mode", "stdio", "--exec",
            agent.to_string_lossy().as_ref(), "--width", "80", "--height", "10",
        ])
        .output()
        .expect("run cli");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "可用程序必须正常出快照：{text}");
    assert!(text.contains("=== Snapshot ==="), "快照头必须在：{text}");
}
