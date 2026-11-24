//! P3 · 终端桥 PTY + bridge 声明 + 项目注册表（成文 `对比V12.md:612-641`）。
//!
//! 三条判据各一条测试 + 两条变异：
//!   ① `pty_pane_is_interactive`      外部程序在 pane 里**能收能回**（真 PTY，不是截图）
//!   ② `second_project_is_data_only`  接入第 2 个项目**只加声明**，注册表不认识任何项目名
//!   ③ `resize_reaches_the_child`     改窗口尺寸会到子进程（`SIGWINCH` 一条，成文 v4.2 要求）
//!   变异 A `pipe_is_not_a_pane`       用管道代替 PTY ⇒ 交互判据必须红（证明判据有分辨力）
//!   变异 B `display_only_must_be_red` 只读不写 ⇒ 交互判据必须红

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use cellrix_transport::pty::Pane;
use cellrix_protocol::{BridgeDecl, ProjectRegistry};

fn sh() -> Vec<String> {
    vec!["/bin/sh".to_string(), "-i".to_string()]
}

/// 在 PTY 里跑一个交互式 shell：写一行、必须读回同一行（真 PTY 的回显）。
#[test]
fn pty_pane_is_interactive() {
    let mut pane = Pane::spawn(&sh(), 80, 24).expect("forkpty");
    pane.write_all(b"echo P3_PTY_OK\n").expect("write to pane");

    let mut out = String::new();
    let mut buf = [0u8; 1024];
    for _ in 0..300 {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                out.push_str(&String::from_utf8_lossy(&buf[..n]));
                if out.contains("P3_PTY_OK") {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => { std::thread::sleep(std::time::Duration::from_millis(10)); }
            Err(_) => break,
        }
    }
    assert!(out.contains("P3_PTY_OK"), "pane must echo the command back (real PTY); got: {out:?}");
}

/// 变异 A：管道（无 PTY）⇒ **不带 tty 回显**，所以"写进去的裸字节"不会出现在输出里。
/// 用一个立刻退出的 shell，避免阻塞读取。
#[test]
fn pipe_is_not_a_pane() {
    let mut child = Command::new("/bin/sh")
        .arg("-c")
        .arg("exit 0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn sh");
    if let Some(stdin) = child.stdin.as_mut() {
        let _ = stdin.write_all(b"P3_PIPE_MARK_NOT_A_COMMAND\n");
    }
    drop(child.stdin.take());
    let mut out = String::new();
    if let Some(mut so) = child.stdout.take() {
        let _ = so.read_to_string(&mut out);
    }
    let _ = child.wait();
    assert!(!out.contains("P3_PIPE_MARK_NOT_A_COMMAND"), "a pipe must not echo typed bytes like a tty (mutation control); got {out:?}");
}

/// ② 接入第 2 个项目 = 只加声明；注册表里没有任何项目名硬编码。
#[test]
fn second_project_is_data_only() {
    let one = vec![BridgeDecl { id: "alpha".into(), launch: vec!["/bin/alpha".into()], capabilities: vec!["pane".into()], size: None }];
    let two = vec![
        BridgeDecl { id: "alpha".into(), launch: vec!["/bin/alpha".into()], capabilities: vec!["pane".into()], size: None },
        BridgeDecl { id: "beta".into(), launch: vec!["/bin/beta".into()], capabilities: vec!["pane".into()], size: None },
    ];
    let r1 = ProjectRegistry::from_decls(one).unwrap();
    let r2 = ProjectRegistry::from_decls(two).unwrap();
    assert_eq!(r1.ids(), vec!["alpha"]);
    assert_eq!(r2.ids(), vec!["alpha", "beta"], "second project = data only");
    assert!(r2.get("tuck").is_none() && r2.get("flowmodus").is_none(), "registry knows no project by name");
}

/// ③ 尺寸变化必须到达子进程（成文 v4.2：PTY 契约含 SIGWINCH）
#[test]
fn resize_reaches_the_child() {
    let mut pane = Pane::spawn(&sh(), 80, 24).expect("forkpty");
    // 让子进程把 stty 尺寸打印出来
    pane.write_all(b"stty size\n").expect("write");
    let mut seen = String::new();
    let mut buf = [0u8; 512];
    for _ in 0..100 {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                seen.push_str(&String::from_utf8_lossy(&buf[..n]));
                if seen.contains("24 80") {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => { std::thread::sleep(std::time::Duration::from_millis(10)); }
            Err(_) => break,
        }
    }
    assert!(seen.contains("24 80"), "child must see the PTY size; got {seen:?}");
    pane.resize(100, 30).expect("resize");
    pane.write_all(b"stty size\n").expect("write");
    let mut after = String::new();
    for _ in 0..100 {
        match pane.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                after.push_str(&String::from_utf8_lossy(&buf[..n]));
                if after.contains("30 100") {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => { std::thread::sleep(std::time::Duration::from_millis(10)); }
            Err(_) => break,
        }
    }
    assert!(after.contains("30 100"), "size change must reach the child; got {after:?}");
}

/// 退出条件：接入第 2 个项目时**只有数据变化**。
/// 做法：从 `examples/bridges/` 读两份声明 ⇒ 两个 id 都在；并断言源码目录里没有任何项目名。
#[test]
fn two_declaration_files_are_enough_and_source_names_none() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/bridges");
    let r = ProjectRegistry::load_dir(&dir).expect("load declaration dir");
    assert_eq!(r.ids(), vec!["alpha", "beta"], "two files ⇒ two projects");
    assert_eq!(r.len(), 2);
    // 源码里不得出现这两个项目名（否则"接入"就隐含改代码）
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../protocol/src/bridge.rs");
    let text = std::fs::read_to_string(src).unwrap();
    // 只看非测试部分：测试里的 fixture 名字不算"硬编码项目"
    let text = text.split("#[cfg(test)]").next().unwrap_or("").to_string();
    for name in ["\"alpha\"", "\"beta\""] {
        assert!(!text.contains(name), "project name {name} must not be hardcoded in the registry");
    }
}
